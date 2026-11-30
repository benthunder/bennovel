use crate::entities::{
    ai_book, chapter, chapter_translation as text, glossary_entry, novel, segment,
};
use crate::{begin_write, chapter_at, chapter_ids, db_err};
use bennovel_core::modules::translate::{
    ChapterVersion, DraftPart, DraftText, Mark, PublishedText, SavedText, SourceText,
    TranslationRepo, Version,
};
use bennovel_core::shared::block::{paragraphs, segment_of, segment_paragraph};
use bennovel_core::shared::{now_iso, AppError};
use sea_orm::sea_query::{Expr, ExprTrait, Func, OnConflict};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder,
    QuerySelect,
};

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

/// The segments of one version of a chapter.
fn segments_of(at: &ChapterVersion) -> sea_orm::DeleteMany<segment::Entity> {
    segment::Entity::delete_many()
        .filter(segment::Column::ChapterId.eq(at.chapter_id))
        .filter(segment::Column::Lang.eq(&at.lang))
        .filter(segment::Column::Style.eq(&at.style))
}

/// Writes `blocks` as the segments at positions `start..`, replacing those there; an
/// empty block leaves no segment at its position.
async fn put_blocks(
    db: &impl ConnectionTrait,
    at: &ChapterVersion,
    start: usize,
    blocks: &[String],
) -> Result<(), AppError> {
    for (k, block) in blocks.iter().enumerate() {
        let position = (start + k) as i64;
        let Some((kind, content)) = segment_of(block) else {
            segments_of(at)
                .filter(segment::Column::Position.eq(position))
                .exec(db)
                .await
                .map_err(db_err)?;
            continue;
        };
        let row = segment::ActiveModel {
            chapter_id: Set(at.chapter_id),
            lang: Set(at.lang.clone()),
            style: Set(at.style.clone()),
            position: Set(position),
            r#type: Set(kind.to_string()),
            content: Set(content),
            ..Default::default()
        };
        let upsert = OnConflict::columns([
            segment::Column::ChapterId,
            segment::Column::Lang,
            segment::Column::Style,
            segment::Column::Position,
        ])
        .update_columns([segment::Column::Type, segment::Column::Content])
        .to_owned();
        segment::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(db)
            .await
            .map_err(db_err)?;
    }
    Ok(())
}

/// The AI row of a version, for an insert.
fn ai_text(at: &ChapterVersion, state: &str, title: &str) -> text::ActiveModel {
    let now = now_iso();
    text::ActiveModel {
        chapter_id: Set(at.chapter_id),
        lang: Set(at.lang.clone()),
        style: Set(Some(at.style.clone())),
        source: Set("ai".into()),
        state: Set(state.into()),
        title: Set(title.to_string()),
        content: Set(String::new()),
        word_count: Set(0),
        model: Set(None),
        created_at: Set(now.clone()),
        updated_at: Set(now),
        ..Default::default()
    }
}

fn version_key() -> [text::Column; 3] {
    [
        text::Column::ChapterId,
        text::Column::Lang,
        text::Column::Style,
    ]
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

    async fn positions(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Vec<i64>, AppError> {
        let placed = self.placed(chapter_id, lang, style).await?;
        Ok(placed.into_iter().map(|(at, _)| at).collect())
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

    async fn source(&self, chapter_id: i64) -> Result<Option<SourceText>, AppError> {
        let rows = text::Entity::find()
            .filter(text::Column::ChapterId.eq(chapter_id))
            .filter(text::Column::Source.ne("ai"))
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let found = chapter::Entity::find_by_id(chapter_id)
            .find_also_related(novel::Entity)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        let original = found
            .and_then(|(_, b)| b)
            .map(|b| b.original_lang)
            .unwrap_or_default();
        // The book's own language first, its original before a human translation.
        let Some(row) = rows
            .into_iter()
            .max_by_key(|r| (r.lang == original, r.source == "original"))
        else {
            return Ok(None);
        };
        let mut blocks = self.placed(chapter_id, &row.lang, "").await?;
        if blocks.is_empty() {
            blocks = paragraphs(&row.content)
                .into_iter()
                .enumerate()
                .map(|(i, p)| (i as i64, p))
                .collect();
        }
        Ok(Some(SourceText {
            title: row.title,
            blocks,
        }))
    }

    async fn glossary(&self, novel_id: i64, lang: &str) -> Result<Vec<(String, String)>, AppError> {
        glossary_entry::Entity::find()
            .select_only()
            .columns([
                glossary_entry::Column::TermKey,
                glossary_entry::Column::Value,
            ])
            .filter(glossary_entry::Column::NovelId.eq(novel_id))
            .filter(glossary_entry::Column::Lang.eq(lang))
            .order_by_asc(glossary_entry::Column::TermKey)
            .limit(200)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)
    }

    async fn save(&self, saved: &SavedText) -> Result<(), AppError> {
        let tx = begin_write(&self.db).await?;
        let mut row = ai_text(&saved.at, "published", &saved.title);
        row.word_count = Set(saved.word_count);
        row.model = Set(Some(saved.model.clone()));
        let upsert = OnConflict::columns(version_key())
            .update_columns([
                text::Column::Title,
                text::Column::Content,
                text::Column::WordCount,
                text::Column::Model,
                text::Column::Source,
                text::Column::State,
                text::Column::UpdatedAt,
            ])
            .to_owned();
        text::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(&tx)
            .await
            .map_err(db_err)?;
        segments_of(&saved.at).exec(&tx).await.map_err(db_err)?;
        put_blocks(&tx, &saved.at, 0, &saved.paragraphs).await?;
        tx.commit().await.map_err(db_err)
    }

    async fn patch_published(
        &self,
        at: &ChapterVersion,
        blocks: &[(i64, String)],
    ) -> Result<bool, AppError> {
        let tx = begin_write(&self.db).await?;
        let found = text::Entity::find()
            .filter(text::Column::ChapterId.eq(at.chapter_id))
            .filter(text::Column::Lang.eq(&at.lang))
            .filter(text::Column::Style.eq(&at.style))
            .filter(text::Column::Source.eq("ai"))
            .filter(text::Column::State.eq("published"))
            .one(&tx)
            .await
            .map_err(db_err)?;
        let Some(row) = found else {
            return Ok(false);
        };
        for (position, block) in blocks.iter().filter(|(_, b)| !b.trim().is_empty()) {
            put_blocks(&tx, at, *position as usize, std::slice::from_ref(block)).await?;
        }
        // Synced like any change to the chapter's text.
        text::Entity::update_many()
            .col_expr(text::Column::UpdatedAt, Expr::value(now_iso()))
            .filter(text::Column::Id.eq(row.id))
            .exec(&tx)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        Ok(true)
    }

    async fn place_draft(&self, part: &DraftPart) -> Result<bool, AppError> {
        let at = &part.at;
        let row = ai_text(at, "draft", &part.title);
        // A published version stays as it is until the chapter is saved again.
        let upsert = OnConflict::columns(version_key())
            .update_column(text::Column::UpdatedAt)
            .action_and_where(ExprTrait::eq(
                Expr::col((text::Entity, text::Column::State)),
                "draft",
            ))
            .to_owned();
        text::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        if self
            .ai_row(at.chapter_id, &at.lang, &at.style, "draft")
            .await?
            .is_none()
        {
            return Ok(false);
        }
        for (position, picture) in &part.pictures {
            put_blocks(&self.db, at, *position, std::slice::from_ref(picture)).await?;
        }
        put_blocks(&self.db, at, part.start, &part.blocks).await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        seed_book, seed_chapter_text, seed_chapters, seed_segment, seed_translation, test_db,
    };
    use bennovel_core::modules::translate::{Mode, TranslationService};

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

    fn version(chapter_id: i64) -> ChapterVersion {
        ChapterVersion {
            chapter_id,
            lang: "vi".into(),
            style: "natural".into(),
        }
    }

    #[tokio::test]
    async fn reads_the_chapters_own_text_and_the_glossary() {
        let db = seeded().await;
        let row = glossary_entry::ActiveModel {
            novel_id: Set(1),
            term_key: Set("Night".into()),
            lang: Set("vi".into()),
            value: Set("Đêm".into()),
            note: Set(None),
            created_at: Set(String::new()),
            updated_at: Set(String::new()),
            ..Default::default()
        };
        glossary_entry::Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        let repo = SeaOrmTranslationRepo::new(db);
        let source = repo.source(1).await.unwrap().unwrap();
        assert_eq!(
            (source.title.as_str(), source.blocks),
            ("T en", vec![(0, "Night.".into())])
        );
        assert!(repo.source(3).await.unwrap().is_none());
        let terms = repo.glossary(1, "vi").await.unwrap();
        assert_eq!(terms, vec![("Night".to_string(), "Đêm".to_string())]);
    }

    #[tokio::test]
    async fn a_draft_fills_part_by_part_then_is_published() {
        let repo = SeaOrmTranslationRepo::new(seeded().await);
        let part = |start: usize, blocks: &[&str]| DraftPart {
            at: version(2),
            title: "Nháp".into(),
            start,
            blocks: blocks.iter().map(|b| b.to_string()).collect(),
            pictures: vec![(1, "\u{FFFC}img".into())],
        };
        assert!(repo.place_draft(&part(2, &["Hai.", ""])).await.unwrap());
        let (_, blocks) = repo.draft(2, "vi", "natural").await.unwrap().unwrap();
        let got: Vec<_> = blocks.iter().map(|(p, _)| *p).collect();
        // The seed's draft already had position 4.
        assert_eq!(got, vec![1, 2, 4]);
        assert_eq!(repo.positions(2, "vi", "natural").await.unwrap(), got);
        let saved = SavedText {
            at: version(2),
            title: "Chương".into(),
            paragraphs: vec!["Một.".into(), "Hai.".into()],
            word_count: 2,
            model: "m".into(),
        };
        repo.save(&saved).await.unwrap();
        let got = repo.published(2, "vi", "natural").await.unwrap().unwrap();
        assert_eq!((got.title.as_str(), got.paragraphs.len()), ("Chương", 2));
        let patch = [(1, "Hai mới.".to_string()), (0, String::new())];
        assert!(repo.patch_published(&version(2), &patch).await.unwrap());
        let none = ChapterVersion {
            style: "literal".into(),
            ..version(2)
        };
        assert!(!repo.patch_published(&none, &patch).await.unwrap());
        let got = repo.published(2, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(got.paragraphs, vec!["Một.", "Hai mới."]);
        // A published chapter is not a draft again until it is saved again.
        assert!(!repo.place_draft(&part(0, &["X."])).await.unwrap());
        let got = repo.published(2, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(got.paragraphs, vec!["Một.", "Hai mới."]);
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
