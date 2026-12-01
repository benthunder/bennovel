use crate::entities::{
    chapter, chapter_image, chapter_translation as text, novel, novel_translation,
};
use crate::{db_err, version_paragraphs};
use bennovel_core::modules::books::{Picture, ShelfRepo, StoredBook, StoredChapter};
use bennovel_core::modules::translate::ChapterVersion;
use bennovel_core::shared::AppError;
use sea_orm::sea_query::Expr;
use sea_orm::{ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};
use std::collections::HashMap;

/// `ShelfRepo` on the library file through SeaORM.
pub struct SeaOrmShelfRepo {
    db: DatabaseConnection,
}

impl SeaOrmShelfRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// The titles of a book's chapters in its original text.
    async fn titles(&self, ids: Vec<i64>, lang: &str) -> Result<HashMap<i64, String>, AppError> {
        let rows = text::Entity::find()
            .filter(text::Column::ChapterId.is_in(ids))
            .filter(text::Column::Lang.eq(lang))
            .filter(text::Column::Source.eq("original"))
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(|r| (r.chapter_id, r.title)).collect())
    }
}

impl ShelfRepo for SeaOrmShelfRepo {
    async fn stored(&self, novel_id: i64) -> Result<Option<StoredBook>, AppError> {
        let Some(book) = novel::Entity::find_by_id(novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(None);
        };
        let lang = book.original_lang;
        let Some(named) = novel_translation::Entity::find_by_id((novel_id, lang.clone()))
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(None);
        };
        let rows = chapter::Entity::find()
            .filter(chapter::Column::NovelId.eq(novel_id))
            .order_by_asc(chapter::Column::Number)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let mut titles = self
            .titles(rows.iter().map(|c| c.id).collect(), &lang)
            .await?;
        let chapters = rows
            .into_iter()
            .map(|c| StoredChapter {
                id: c.id,
                title: titles.remove(&c.id).unwrap_or_default(),
                number: c.display_number,
                pages: match (c.page_from, c.page_to) {
                    (Some(a), Some(b)) => Some([a as u32, b as u32]),
                    _ => None,
                },
            })
            .collect();
        Ok(Some(StoredBook {
            novel_id,
            title: named.title,
            lang,
            format: book.source_format,
            chapters,
        }))
    }

    async fn set_pages(&self, chapter_id: i64, pages: [u32; 2]) -> Result<(), AppError> {
        chapter::Entity::update_many()
            .col_expr(chapter::Column::PageFrom, Expr::value(pages[0] as i64))
            .col_expr(chapter::Column::PageTo, Expr::value(pages[1] as i64))
            .filter(chapter::Column::Id.eq(chapter_id))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn chapter_text(&self, chapter_id: i64, lang: &str) -> Result<Vec<String>, AppError> {
        let readable = Condition::any()
            .add(text::Column::Source.ne("ai"))
            .add(text::Column::State.eq("published"));
        let rows = text::Entity::find()
            .filter(text::Column::ChapterId.eq(chapter_id))
            .filter(text::Column::Lang.eq(lang))
            .filter(readable)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        // The original first; otherwise the newest text in the book's language.
        let Some(row) = rows.into_iter().max_by(|a, b| {
            let key = |r: &text::Model| (r.source == "original", r.updated_at.clone());
            key(a).cmp(&key(b))
        }) else {
            return Ok(Vec::new());
        };
        let at = ChapterVersion {
            chapter_id,
            lang: lang.into(),
            style: row.style.unwrap_or_default(),
        };
        version_paragraphs(&self.db, &at, &row.content).await
    }

    async fn picture(&self, novel_id: i64, key: &str) -> Result<Option<Picture>, AppError> {
        let found = chapter_image::Entity::find_by_id((novel_id, key.to_string()))
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(found.map(|p| Picture {
            mime: p.mime,
            bytes: p.data,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::books::SeaOrmImportRepo;
    use crate::testing::test_db;
    use bennovel_core::modules::books::{ImportService, ReadService};
    use bennovel_core::testing::FakeImportSource;

    #[tokio::test]
    async fn the_service_reads_back_an_imported_book_through_sea_orm() {
        let db = test_db().await;
        let mut source = FakeImportSource::new(&[
            (None, &["Lời nói đầu của tác giả.", "\u{FFFC}a.png"]),
            (Some("Chương 1"), &["Ngày xưa có một cô bé.", "Hết chương."]),
            (Some("Chương 2"), &[]),
        ])
        .with_picture("a.png");
        let id = ImportService::new(SeaOrmImportRepo::new(db.clone()))
            .import(&mut source, Some("epub".into()), "t.epub", &mut |_, _| {})
            .await
            .unwrap();
        let read = ReadService::new(SeaOrmShelfRepo::new(db));
        let book = read.open(id, None).await.unwrap();
        assert_eq!(
            (book.lang.as_str(), book.format.as_deref()),
            ("vi", Some("epub"))
        );
        let titles: Vec<_> = book.chapters.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["", "Chương 1", "Chương 2"]);
        let text = read.chapter(book.chapters[1].id, &book.lang).await.unwrap();
        assert_eq!(text, ["Ngày xưa có một cô bé.", "Hết chương."]);
        assert!(read
            .chapter(book.chapters[2].id, "vi")
            .await
            .unwrap()
            .is_empty());
        assert!(read.picture(id, "a.png").await.unwrap().is_some());
        assert!(read.picture(id, "b.png").await.unwrap().is_none());
        assert!(read.open(id + 1, None).await.is_err());
    }
}
