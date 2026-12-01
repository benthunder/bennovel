use crate::db_err;
use crate::entities::{chapter, chapter_translation, segment};
use bennovel_core::modules::replace_rules::Rule;
use bennovel_core::modules::wiki::{RenameWords, TranslationRewriter, WIKI_LANG};
use bennovel_core::shared::{now_iso, AppError};
use sea_orm::sea_query::Expr;
use sea_orm::{
    ColumnTrait, DatabaseConnection, EntityTrait, JoinType, QueryFilter, QuerySelect, RelationTrait,
};

/// `TranslationRewriter` on the library file through SeaORM: the Vietnamese AI
/// paragraphs (`segments`) and chapter titles.
pub struct SeaOrmTranslationRewriter {
    db: DatabaseConnection,
}

impl SeaOrmTranslationRewriter {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// The book's translated paragraphs written over; returns them with their
    /// (chapter, style).
    async fn paragraphs(
        &self,
        novel_id: i64,
        rename: &RenameWords,
    ) -> Result<Vec<(i64, String)>, AppError> {
        let rows = segment::Entity::find()
            .join(JoinType::InnerJoin, segment::Relation::Chapter.def())
            .filter(chapter::Column::NovelId.eq(novel_id))
            .filter(segment::Column::Lang.eq(WIKI_LANG))
            .filter(segment::Column::Style.ne(""))
            .filter(segment::Column::Type.eq("text"))
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let mut changed = Vec::new();
        for row in rows {
            let Some(content) = rename.fix_sentences(&row.content) else {
                continue;
            };
            segment::Entity::update_many()
                .col_expr(segment::Column::Content, Expr::value(content))
                .filter(segment::Column::Id.eq(row.id))
                .exec(&self.db)
                .await
                .map_err(db_err)?;
            changed.push((row.chapter_id, row.style));
        }
        Ok(changed)
    }

    /// The book's Vietnamese chapter titles written over; returns how many changed.
    async fn titles(&self, novel_id: i64, rename: &RenameWords) -> Result<usize, AppError> {
        let rows = chapter_translation::Entity::find()
            .join(
                JoinType::InnerJoin,
                chapter_translation::Relation::Chapter.def(),
            )
            .filter(chapter::Column::NovelId.eq(novel_id))
            .filter(chapter_translation::Column::Lang.eq(WIKI_LANG))
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let mut changed = 0;
        for row in rows {
            let Some(title) = rename.fix(&row.title) else {
                continue;
            };
            chapter_translation::Entity::update_many()
                .col_expr(chapter_translation::Column::Title, Expr::value(title))
                .col_expr(
                    chapter_translation::Column::UpdatedAt,
                    Expr::value(now_iso()),
                )
                .filter(chapter_translation::Column::Id.eq(row.id))
                .exec(&self.db)
                .await
                .map_err(db_err)?;
            changed += 1;
        }
        Ok(changed)
    }

    /// A changed translation is the newer one when the library syncs.
    async fn touch(&self, chapter_id: i64, style: &str) -> Result<(), AppError> {
        chapter_translation::Entity::update_many()
            .col_expr(
                chapter_translation::Column::UpdatedAt,
                Expr::value(now_iso()),
            )
            .filter(chapter_translation::Column::ChapterId.eq(chapter_id))
            .filter(chapter_translation::Column::Lang.eq(WIKI_LANG))
            .filter(chapter_translation::Column::Style.eq(style))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

impl TranslationRewriter for SeaOrmTranslationRewriter {
    async fn rewrite(&self, novel_id: i64, rules: &[Rule]) -> Result<usize, AppError> {
        let Some(rename) = RenameWords::new(rules) else {
            return Ok(0);
        };
        let mut paragraphs = self.paragraphs(novel_id, &rename).await?;
        let changed = paragraphs.len() + self.titles(novel_id, &rename).await?;
        paragraphs.sort();
        paragraphs.dedup();
        for (chapter_id, style) in paragraphs {
            self.touch(chapter_id, &style).await?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        seed_book, seed_chapter_text, seed_chapters, seed_segment, seed_translation, test_db,
    };

    fn rule(find: &str, replace: &str) -> Rule {
        Rule {
            find: find.into(),
            replace: replace.into(),
        }
    }

    async fn seeded() -> DatabaseConnection {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 2).await;
        seed_chapter_text(&db, 1, "vi", Some("natural"), "published").await;
        seed_chapter_text(&db, 2, "vi", Some("natural"), "published").await;
        seed_translation(&db, 1, 0, &["Tuyết Hui cười.", "Tuyết Huiên ở lại."]).await;
        seed_translation(&db, 2, 0, &["Không ai."]).await;
        seed_segment(&db, 1, 0, &["Tuyết Hui smiled."]).await;
        db
    }

    async fn texts(db: &DatabaseConnection) -> Vec<(String, String)> {
        let rows = segment::Entity::find().all(db).await.unwrap();
        rows.into_iter().map(|r| (r.lang, r.content)).collect()
    }

    #[tokio::test]
    async fn writes_the_name_into_the_translated_paragraphs_and_titles_only() {
        let db = seeded().await;
        let rewriter = SeaOrmTranslationRewriter::new(db.clone());
        let n = rewriter
            .rewrite(1, &[rule("Tuyết Hui", "Tuyết Huy"), rule("T vi", "Chương")])
            .await
            .unwrap();
        // One paragraph and both titles.
        assert_eq!(n, 3);
        let all = texts(&db).await;
        assert!(all.contains(&(
            "vi".into(),
            r#"["Tuyết Huy cười.","Tuyết Huiên ở lại."]"#.into()
        )));
        assert!(all.contains(&("en".into(), r#"["Tuyết Hui smiled."]"#.into())));
        let rows = chapter_translation::Entity::find().all(&db).await.unwrap();
        assert!(rows.iter().all(|r| r.title == "Chương"));
        // The changed chapter is the newer one when the library syncs.
        assert!(rows.iter().all(|r| r.updated_at.as_str() > "2026-01-09"));
    }

    #[tokio::test]
    async fn rules_that_change_nothing_touch_nothing() {
        let db = seeded().await;
        let rewriter = SeaOrmTranslationRewriter::new(db.clone());
        assert_eq!(rewriter.rewrite(1, &[rule("x", "x")]).await.unwrap(), 0);
        assert_eq!(rewriter.rewrite(1, &[rule("Ai", "B")]).await.unwrap(), 0);
        let rows = chapter_translation::Entity::find().all(&db).await.unwrap();
        assert_eq!(rows[0].updated_at, "2026-01-01");
    }

    #[tokio::test]
    async fn a_merge_writes_the_kept_name_through_the_core_service() {
        use crate::entities::wiki_entry;
        use crate::modules::wiki::{SeaOrmChapterFactsRepo, SeaOrmWikiRepo};
        use crate::testing::wiki_entry_row;
        use bennovel_core::modules::wiki::{MergePick, WikiMergeService};
        use bennovel_core::testing::FakeNameIndex;
        use sea_orm::ActiveValue::Set;

        let db = seeded().await;
        for (uid, name, vi) in [
            ("a", "Seol-Hwi", "Tuyết Huy"),
            ("b", "Seolhwi", "Tuyết Hui"),
        ] {
            let mut row = wiki_entry_row(1, uid, name, Some(1));
            row.names = Set(format!(r#"{{"vi":"{vi}"}}"#));
            row.aliases = Set("[]".into());
            wiki_entry::Entity::insert(row)
                .exec_without_returning(&db)
                .await
                .unwrap();
        }
        let service = WikiMergeService::new(
            SeaOrmWikiRepo::new(db.clone()),
            SeaOrmChapterFactsRepo::new(db.clone()),
            FakeNameIndex::default(),
            SeaOrmTranslationRewriter::new(db.clone()),
        );
        let pick = MergePick {
            from_uid: "b".into(),
            into_uid: "a".into(),
        };
        let done = service.apply_kept(1, &[pick], &[]).await.unwrap();
        assert_eq!(done.merged, 1);
        assert!(texts(&db).await.contains(&(
            "vi".into(),
            r#"["Tuyết Huy cười.","Tuyết Huiên ở lại."]"#.into()
        )));
    }
}
