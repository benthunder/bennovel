use crate::db_err;
use crate::entities::{chapter, segment};
use bennovel_core::modules::wiki::spelling::loose_ascii;
use bennovel_core::modules::wiki::{Paragraph, PassageRepo, WIKI_LANG};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::Expr;
use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
};

/// `PassageRepo` on the library file through SeaORM.
pub struct SeaOrmPassageRepo {
    db: DatabaseConnection,
}

impl SeaOrmPassageRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// The chapter ids of a book in reading order.
    async fn chapter_ids(&self, novel_id: i64) -> Result<Vec<i64>, AppError> {
        chapter::Entity::find()
            .select_only()
            .column(chapter::Column::Id)
            .filter(chapter::Column::NovelId.eq(novel_id))
            .order_by_asc(chapter::Column::Number)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)
    }
}

/// Text blocks of one side: the original (no style) or the Vietnamese translation.
fn side(raw: bool) -> Condition {
    let text = Condition::all().add(segment::Column::Type.eq("text"));
    match raw {
        true => text.add(segment::Column::Style.eq("")),
        false => text
            .add(segment::Column::Lang.eq(WIKI_LANG))
            .add(segment::Column::Style.ne("")),
    }
}

fn sentences(content: &str) -> Vec<String> {
    serde_json::from_str(content).unwrap_or_default()
}

impl PassageRepo for SeaOrmPassageRepo {
    async fn paragraphs_with(
        &self,
        novel_id: i64,
        name: &str,
        raw: bool,
        first: Option<i64>,
        limit: usize,
    ) -> Result<Vec<Paragraph>, AppError> {
        // why: the name may be written with other joins ("Baek-ho" for "Baek Ho"), so the
        // paragraph is also flattened in SQL; SeaORM has no `replace`/`instr` helpers.
        let holds = Expr::cust_with_values(
            "(instr(segments.content, ?) > 0 or instr(replace(replace(replace(replace(\
             lower(segments.content), '-', ''), ' ', ''), '_', ''), '·', ''), ?) > 0)",
            [name.to_string(), loose_ascii(name)],
        );
        let first_last = Expr::cust_with_values("segments.chapter_id <> ?", [first.unwrap_or(-1)]);
        let rows: Vec<(i64, i64, String)> = segment::Entity::find()
            .select_only()
            .columns([
                segment::Column::ChapterId,
                segment::Column::Position,
                segment::Column::Content,
            ])
            .inner_join(chapter::Entity)
            .filter(chapter::Column::NovelId.eq(novel_id))
            .filter(side(raw))
            .filter(holds)
            .order_by_asc(first_last)
            .order_by_asc(chapter::Column::Number)
            .order_by_asc(segment::Column::Position)
            .limit(limit as u64)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let order = self.chapter_ids(novel_id).await?;
        Ok(rows
            .into_iter()
            .map(|(chapter_id, position, content)| Paragraph {
                chapter_id,
                position,
                number: order.iter().position(|id| *id == chapter_id).unwrap_or(0) as i64 + 1,
                sentences: sentences(&content),
            })
            .collect())
    }

    async fn sentences_at(
        &self,
        chapter_id: i64,
        position: i64,
        raw: bool,
    ) -> Result<Vec<String>, AppError> {
        let found = segment::Entity::find()
            .filter(segment::Column::ChapterId.eq(chapter_id))
            .filter(segment::Column::Position.eq(position))
            .filter(side(raw))
            .order_by_asc(segment::Column::Style)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(found.map(|s| sentences(&s.content)).unwrap_or_default())
    }

    async fn chapter_at(&self, novel_id: i64, index: usize) -> Result<Option<i64>, AppError> {
        chapter::Entity::find()
            .select_only()
            .column(chapter::Column::Id)
            .filter(chapter::Column::NovelId.eq(novel_id))
            .order_by_asc(chapter::Column::Number)
            .offset(index as u64)
            .into_tuple()
            .one(&self.db)
            .await
            .map_err(db_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::{SeaOrmChapterFactsRepo, SeaOrmWikiRepo};
    use crate::testing::{
        seed_book, seed_chapters, seed_segment, seed_translation, seed_wiki_entry, test_db,
    };
    use bennovel_core::modules::wiki::{RetranslateService, RetranslateTarget};
    use bennovel_core::testing::{FakeChat, FakeNameIndex, FakeTranslationRewriter};
    use serde_json::json;
    use std::sync::Arc;

    async fn seeded() -> DatabaseConnection {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 2).await;
        seed_segment(&db, 1, 5, &["Night.", "Seol-Hwi drew.", "Still."]).await;
        seed_translation(&db, 1, 5, &["Đêm.", "Tuyết Hui rút.", "Lặng."]).await;
        seed_segment(&db, 2, 1, &["BAEKHO laughed."]).await;
        seed_segment(&db, 2, 2, &["Then Seol-Hwi left."]).await;
        db
    }

    #[tokio::test]
    async fn finds_a_name_as_written_or_flattened_with_the_first_chapter_first() {
        let repo = SeaOrmPassageRepo::new(seeded().await);
        let found = repo
            .paragraphs_with(1, "Seol-Hwi", true, Some(2), 10)
            .await
            .unwrap();
        let at: Vec<_> = found.iter().map(|p| (p.number, p.position)).collect();
        assert_eq!(at, vec![(2, 2), (1, 5)]);
        let found = repo
            .paragraphs_with(1, "Baek Ho", true, None, 10)
            .await
            .unwrap();
        assert_eq!(found[0].sentences, vec!["BAEKHO laughed."]);
        let vi = repo
            .paragraphs_with(1, "Tuyết Hui", false, None, 10)
            .await
            .unwrap();
        assert_eq!(vi.len(), 1);
        assert_eq!(
            repo.paragraphs_with(1, "Seol-Hwi", true, None, 1)
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn reads_a_paragraph_of_each_side_and_a_chapter_by_index() {
        let repo = SeaOrmPassageRepo::new(seeded().await);
        assert_eq!(
            repo.sentences_at(1, 5, false).await.unwrap()[1],
            "Tuyết Hui rút."
        );
        assert_eq!(repo.sentences_at(1, 5, true).await.unwrap()[0], "Night.");
        assert!(repo.sentences_at(2, 1, false).await.unwrap().is_empty());
        assert_eq!(repo.chapter_at(1, 1).await.unwrap(), Some(2));
        assert_eq!(repo.chapter_at(1, 9).await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_retranslate_service_finds_passages_through_sea_orm() {
        let db = seeded().await;
        seed_wiki_entry(&db, 1, "a", "Seol-Hwi", None).await;
        let service = RetranslateService::new(
            SeaOrmWikiRepo::new(db.clone()),
            SeaOrmPassageRepo::new(db.clone()),
            SeaOrmChapterFactsRepo::new(db),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let llm = Arc::new(FakeChat::new(vec![json!(
            r#"{"raw":"Seol-Hwi","name":"Tuyết Huy","kind":"character","why":""}"#
        )]));
        let target = RetranslateTarget {
            uid: Some("a".into()),
            ..Default::default()
        };
        let p = service.ask(llm, 1, &target).await.unwrap();
        assert_eq!(p.name, "Tuyết Huy");
        assert_eq!(p.contexts.len(), 2);
        assert_eq!(p.contexts[0].raw, "Night. Seol-Hwi drew. Still.");
        assert_eq!(p.contexts[0].translated, "Đêm. Tuyết Hui rút. Lặng.");
    }
}
