use crate::entities::{ai_book, chapter, chapter_translation as text, novel, segment};
use crate::{chapter_at, chapter_ids, db_err};
use bennovel_core::modules::translate::{DraftText, Mark, PublishedText, TranslationRepo, Version};
use bennovel_core::shared::block::{paragraphs, segment_paragraph};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::{Expr, Func};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect};

/// `TranslationRepo` on the library file through SeaORM.
pub struct SeaOrmTranslationRepo {
    db: DatabaseConnection,
}

impl SeaOrmTranslationRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// The AI row of a chapter in `lang` and `style` in `state`.
    async fn ai_row(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
        state: &str,
    ) -> Result<Option<text::Model>, AppError> {
        text::Entity::find()
            .filter(text::Column::ChapterId.eq(chapter_id))
            .filter(text::Column::Lang.eq(lang))
            .filter(text::Column::Style.eq(style))
            .filter(text::Column::Source.eq("ai"))
            .filter(text::Column::State.eq(state))
            .one(&self.db)
            .await
            .map_err(db_err)
    }

    /// A chapter's blocks in `lang` and `style`, with their positions.
    async fn placed(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Vec<(i64, String)>, AppError> {
        let rows: Vec<(i64, String, String)> = segment::Entity::find()
            .select_only()
            .columns([
                segment::Column::Position,
                segment::Column::Type,
                segment::Column::Content,
            ])
            .filter(segment::Column::ChapterId.eq(chapter_id))
            .filter(segment::Column::Lang.eq(lang))
            .filter(segment::Column::Style.eq(style))
            .order_by_asc(segment::Column::Position)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|(position, kind, content)| (position, segment_paragraph(&kind, &content)))
            .collect())
    }

    /// The language the book is written in: the one the AI found, else its own.
    async fn source_lang(&self, chapter_id: i64) -> Result<String, AppError> {
        let found = chapter::Entity::find_by_id(chapter_id)
            .find_also_related(novel::Entity)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        let Some((chapter, book)) = found else {
            return Ok(String::new());
        };
        let found = ai_book::Entity::find_by_id(chapter.novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(match found {
            Some(b) => b.source_lang,
            None => book.map(|b| b.original_lang).unwrap_or_default(),
        })
    }

    /// The published AI rows of a book's chapters: (chapter, lang, style, model).
    fn published_of(chapters: Vec<i64>) -> sea_orm::Select<text::Entity> {
        text::Entity::find()
            .filter(text::Column::ChapterId.is_in(chapters))
            .filter(text::Column::Source.eq("ai"))
            .filter(text::Column::Style.is_not_null())
            .filter(text::Column::State.eq("published"))
    }
}

impl TranslationRepo for SeaOrmTranslationRepo {
    async fn chapter_at(&self, novel_id: i64, index: usize) -> Result<Option<i64>, AppError> {
        chapter_at(&self.db, novel_id, index).await
    }

    async fn published(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Option<PublishedText>, AppError> {
        let Some(row) = self.ai_row(chapter_id, lang, style, "published").await? else {
            return Ok(None);
        };
        let placed = self.placed(chapter_id, lang, style).await?;
        // why: a row from before segments still keeps its text in `content`.
        let paragraphs = match placed.is_empty() {
            true => paragraphs(&row.content),
            false => placed.into_iter().map(|(_, p)| p).collect(),
        };
        Ok(Some(PublishedText {
            title: row.title,
            paragraphs,
            model: row.model,
            source_lang: self.source_lang(chapter_id).await?,
        }))
    }

    async fn draft(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Option<DraftText>, AppError> {
        let Some(row) = self.ai_row(chapter_id, lang, style, "draft").await? else {
            return Ok(None);
        };
        Ok(Some((
            row.title,
            self.placed(chapter_id, lang, style).await?,
        )))
    }

    async fn versions(&self, novel_id: i64) -> Result<Vec<Version>, AppError> {
        let chapters = chapter_ids(&self.db, novel_id).await?;
        let rows: Vec<(String, Option<String>, i64)> = Self::published_of(chapters)
            .select_only()
            .column(text::Column::Lang)
            .column(text::Column::Style)
            .column_as(
                Expr::from(Func::count(Expr::col(text::Column::Id))),
                "chapters",
            )
            .group_by(text::Column::Lang)
            .group_by(text::Column::Style)
            .order_by_desc(Func::max(Expr::col(text::Column::UpdatedAt)))
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|(lang, style, chapters)| Version {
                lang,
                style: style.unwrap_or_default(),
                chapters,
            })
            .collect())
    }

    async fn marks(&self, novel_id: i64) -> Result<Vec<Mark>, AppError> {
        let chapters = chapter_ids(&self.db, novel_id).await?;
        let rows = Self::published_of(chapters.clone())
            .order_by_desc(text::Column::UpdatedAt)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let index = |id: i64| chapters.iter().position(|c| *c == id).unwrap_or(0) as i64;
        let mut marks: Vec<Mark> = rows
            .into_iter()
            .map(|r| Mark {
                index: index(r.chapter_id),
                lang: r.lang,
                style: r.style.unwrap_or_default(),
                model: r.model,
            })
            .collect();
        // Stable: newest first stays within a chapter.
        marks.sort_by_key(|m| m.index);
        Ok(marks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        seed_book, seed_chapter_text, seed_chapters, seed_segment, seed_translation, test_db,
    };
    use bennovel_core::modules::translate::{Mode, TranslationService};
    use sea_orm::ActiveValue::Set;

    async fn seeded() -> DatabaseConnection {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 3).await;
        // The AI found the book is in English, though it was imported as Vietnamese.
        let found = ai_book::ActiveModel {
            novel_id: Set(1),
            source_lang: Set("en".into()),
        };
        ai_book::Entity::insert(found)
            .exec_without_returning(&db)
            .await
            .unwrap();
        seed_segment(&db, 1, 0, &["Night."]).await;
        seed_chapter_text(&db, 1, "en", None, "published").await;
        seed_chapter_text(&db, 1, "vi", Some("natural"), "published").await;
        seed_translation(&db, 1, 0, &["Đêm.", "Lặng."]).await;
        seed_chapter_text(&db, 2, "vi", Some("natural"), "draft").await;
        seed_translation(&db, 2, 4, &["Nửa."]).await;
        seed_chapter_text(&db, 3, "vi", Some("natural"), "published").await;
        seed_chapter_text(&db, 1, "ja", Some("literal"), "published").await;
        db
    }

    #[tokio::test]
    async fn reads_a_published_text_and_a_draft() {
        let repo = SeaOrmTranslationRepo::new(seeded().await);
        let got = repo.published(1, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(got.paragraphs, vec!["Đêm. Lặng."]);
        assert_eq!(
            (got.title.as_str(), got.source_lang.as_str()),
            ("T vi", "en")
        );
        assert!(repo.published(2, "vi", "natural").await.unwrap().is_none());
        let (title, blocks) = repo.draft(2, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(
            (title.as_str(), blocks),
            ("T vi", vec![(4, "Nửa.".to_string())])
        );
        assert!(repo.draft(1, "vi", "natural").await.unwrap().is_none());
        // Not found by the AI: the language the book was imported in.
        ai_book::Entity::delete_by_id(1)
            .exec(&repo.db)
            .await
            .unwrap();
        assert_eq!(repo.source_lang(1).await.unwrap(), "vi");
    }

    #[tokio::test]
    async fn counts_versions_and_marks_published_texts_only() {
        let repo = SeaOrmTranslationRepo::new(seeded().await);
        let versions = repo.versions(1).await.unwrap();
        let got: Vec<_> = versions
            .iter()
            .map(|v| (v.lang.as_str(), v.style.as_str(), v.chapters))
            .collect();
        assert_eq!(got, vec![("vi", "natural", 2), ("ja", "literal", 1)]);
        let marks = repo.marks(1).await.unwrap();
        let mut got: Vec<_> = marks.iter().map(|m| (m.index, m.lang.as_str())).collect();
        got[..2].sort();
        assert_eq!(got, vec![(0, "ja"), (0, "vi"), (2, "vi")]);
    }

    #[tokio::test]
    async fn the_translation_service_reads_through_sea_orm() {
        let service = TranslationService::new(SeaOrmTranslationRepo::new(seeded().await));
        let got = service
            .chapter(1, 0, "vi", "natural")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(got.mode, Mode::Translate);
        let draft = service.draft(1, 1, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(draft.positions, vec![4]);
    }
}
