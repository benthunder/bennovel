use crate::entities::{chapter, chapter_translation as text, novel, novel_translation, sync_state};
use crate::{begin_write, db_err, get_state, set_state, write_blocks};
use bennovel_core::modules::ocr::{OcrProgress, OcrRepo};
use bennovel_core::modules::translate::ChapterVersion;
use bennovel_core::shared::{now_iso, AppError};
use sea_orm::sea_query::Expr;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, JoinType, QueryFilter,
    QuerySelect, RelationTrait,
};

/// Progress is kept in `sync_state` under `ocr:{novel_id}`.
const PREFIX: &str = "ocr:";

fn key(novel_id: i64) -> String {
    format!("{PREFIX}{novel_id}")
}

/// `OcrRepo` on the library file through SeaORM.
pub struct SeaOrmOcrRepo {
    db: DatabaseConnection,
}

impl SeaOrmOcrRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

async fn put_progress(
    db: &impl ConnectionTrait,
    novel_id: i64,
    progress: OcrProgress,
) -> Result<(), AppError> {
    set_state(db, &key(novel_id), &progress.value()).await
}

impl OcrRepo for SeaOrmOcrRepo {
    async fn progress(&self, novel_id: i64) -> Result<Option<OcrProgress>, AppError> {
        let value = get_state(&self.db, &key(novel_id)).await?;
        Ok(value.as_deref().map(OcrProgress::parse))
    }

    async fn set_progress(&self, novel_id: i64, progress: OcrProgress) -> Result<(), AppError> {
        put_progress(&self.db, novel_id, progress).await
    }

    async fn queued(&self) -> Result<Vec<(i64, usize)>, AppError> {
        let rows = sync_state::Entity::find()
            .filter(sync_state::Column::Key.starts_with(PREFIX))
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let mut queued: Vec<(i64, usize)> = rows
            .into_iter()
            .filter_map(|r| {
                let id = r.key[PREFIX.len()..].parse().ok()?;
                match OcrProgress::parse(&r.value) {
                    OcrProgress::At(i) => Some((id, i)),
                    OcrProgress::Done => None,
                }
            })
            .collect();
        queued.sort();
        Ok(queued)
    }

    async fn title(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        let Some(book) = novel::Entity::find_by_id(novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(None);
        };
        let found = novel_translation::Entity::find_by_id((novel_id, book.original_lang))
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(found.map(|t| t.title))
    }

    async fn save_chapter(
        &self,
        novel_id: i64,
        number: i64,
        paragraphs: &[String],
        words: i64,
        next: OcrProgress,
    ) -> Result<(), AppError> {
        let tx = begin_write(&self.db).await?;
        let original = text::Entity::find()
            .join(JoinType::InnerJoin, text::Relation::Chapter.def())
            .filter(chapter::Column::NovelId.eq(novel_id))
            .filter(chapter::Column::Number.eq(number))
            .filter(text::Column::Source.eq("original"))
            .one(&tx)
            .await
            .map_err(db_err)?;
        if let Some(row) = original {
            text::Entity::update_many()
                .col_expr(text::Column::Content, Expr::value(""))
                .col_expr(text::Column::WordCount, Expr::value(words))
                .col_expr(text::Column::UpdatedAt, Expr::value(now_iso()))
                .filter(text::Column::Id.eq(row.id))
                .exec(&tx)
                .await
                .map_err(db_err)?;
            let at = ChapterVersion {
                chapter_id: row.chapter_id,
                lang: row.lang,
                style: String::new(),
            };
            write_blocks(&tx, &at, paragraphs).await?;
        }
        put_progress(&tx, novel_id, next).await?;
        tx.commit().await.map_err(db_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::segment;
    use crate::testing::{seed_book, seed_chapter_text, seed_chapters, seed_segment, test_db};
    use bennovel_core::modules::ocr::OcrService;
    use bennovel_core::testing::FakeScannedBooks;

    async fn seeded() -> DatabaseConnection {
        let db = test_db().await;
        seed_book(&db, 7, "k7").await;
        seed_chapters(&db, 7, 2).await;
        for chapter in [1, 2] {
            seed_chapter_text(&db, chapter, "en", None, "published").await;
            seed_segment(&db, chapter, 0, &["old"]).await;
        }
        db
    }

    #[tokio::test]
    async fn keeps_each_books_progress_and_lists_those_to_check() {
        let repo = SeaOrmOcrRepo::new(seeded().await);
        assert_eq!(repo.progress(7).await.unwrap(), None);
        repo.set_progress(12, OcrProgress::At(3)).await.unwrap();
        repo.set_progress(7, OcrProgress::At(0)).await.unwrap();
        repo.set_progress(9, OcrProgress::Done).await.unwrap();
        assert_eq!(repo.queued().await.unwrap(), vec![(7, 0), (12, 3)]);
        assert_eq!(repo.progress(9).await.unwrap(), Some(OcrProgress::Done));
        assert!(repo.title(7).await.unwrap().is_some());
        assert_eq!(repo.title(8).await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_service_reads_scans_and_writes_the_chapter_through_sea_orm() {
        let db = seeded().await;
        let service = OcrService::new(
            SeaOrmOcrRepo::new(db.clone()),
            FakeScannedBooks::default().with(7, vec![[1, 2], [3, 4]], &[3]),
        );
        let task = service.next().await.unwrap().unwrap();
        assert_eq!((task.novel_id, task.index), (7, 1));
        let pages = ["Dòng một\ncủa trang ba.".to_string(), "Trang bốn.".into()];
        service.save(7, 1, 2, &pages).await.unwrap();
        let rows = segment::Entity::find()
            .filter(segment::Column::ChapterId.eq(2))
            .all(&db)
            .await
            .unwrap();
        let got: Vec<_> = rows.iter().map(|r| r.content.as_str()).collect();
        assert_eq!(got, [r#"["Dòng một của trang ba."]"#, r#"["Trang bốn."]"#]);
        let chapter = text::Entity::find()
            .filter(text::Column::ChapterId.eq(2))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(chapter.word_count, 7);
        assert!(service.next().await.unwrap().is_none());
    }
}
