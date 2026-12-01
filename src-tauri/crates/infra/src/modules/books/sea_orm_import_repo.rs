use super::sea_orm_books_repo::{SeaOrmBooksRepo, COVER_KEY};
use crate::entities::{
    chapter, chapter_image, chapter_translation as text, novel, novel_translation,
};
use crate::{begin_write, db_err, new_uid, write_blocks};
use bennovel_core::modules::books::{ImportChapter, ImportRepo, NewBook, Picture};
use bennovel_core::modules::translate::ChapterVersion;
use bennovel_core::shared::{now_iso, unique_slug, AppError};
use sea_orm::ActiveValue::Set;
use sea_orm::{ConnectionTrait, DatabaseConnection, EntityTrait};

/// `ImportRepo` on the library file through SeaORM.
pub struct SeaOrmImportRepo {
    db: DatabaseConnection,
}

impl SeaOrmImportRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

/// Adds picture `key` of a book unless it is there.
async fn add_picture(
    db: &impl ConnectionTrait,
    novel_id: i64,
    key: &str,
    picture: &Picture,
) -> Result<(), AppError> {
    let row = chapter_image::ActiveModel {
        novel_id: Set(novel_id),
        key: Set(key.into()),
        mime: Set(picture.mime.clone()),
        data: Set(picture.bytes.clone()),
    };
    let key = [chapter_image::Column::NovelId, chapter_image::Column::Key];
    chapter_image::Entity::insert(row)
        .on_conflict_do_nothing_on(key)
        .exec_without_returning(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// Adds one chapter: its row, its original text row and its blocks.
async fn add_chapter(
    db: &impl ConnectionTrait,
    novel_id: i64,
    lang: &str,
    c: &ImportChapter,
) -> Result<(), AppError> {
    let now = now_iso();
    let row = chapter::ActiveModel {
        novel_id: Set(novel_id),
        number: Set(c.index as i64 + 1),
        published_at: Set(Some(now.clone())),
        created_at: Set(now.clone()),
        updated_at: Set(now.clone()),
        display_number: Set(c.number),
        page_from: Set(c.pages.map(|p| p[0] as i64)),
        page_to: Set(c.pages.map(|p| p[1] as i64)),
        ..Default::default()
    };
    let chapter_id = chapter::Entity::insert(row)
        .exec(db)
        .await
        .map_err(db_err)?
        .last_insert_id;
    let original = text::ActiveModel {
        chapter_id: Set(chapter_id),
        lang: Set(lang.into()),
        style: Set(None),
        source: Set("original".into()),
        state: Set("published".into()),
        title: Set(c.title.clone()),
        // The text itself goes in `segments`, one row per block.
        content: Set(String::new()),
        word_count: Set(c.words),
        model: Set(None),
        created_at: Set(now.clone()),
        updated_at: Set(now),
        ..Default::default()
    };
    text::Entity::insert(original)
        .exec_without_returning(db)
        .await
        .map_err(db_err)?;
    let at = ChapterVersion {
        chapter_id,
        lang: lang.into(),
        style: String::new(),
    };
    write_blocks(db, &at, &c.paragraphs).await
}

impl ImportRepo for SeaOrmImportRepo {
    async fn start(&self, book: &NewBook) -> Result<i64, AppError> {
        let tx = begin_write(&self.db).await?;
        let author_id =
            SeaOrmBooksRepo::author_id(&tx, book.author.as_deref().map(str::trim)).await?;
        let now = now_iso();
        let row = novel::ActiveModel {
            slug: Set(unique_slug(&book.title)),
            author_id: Set(author_id),
            category_slug: Set(None),
            original_lang: Set(book.lang.clone()),
            status: Set("completed".into()),
            published_year: Set(None),
            cover_url: Set(None),
            cover_palette: Set(None),
            chapter_count: Set(book.chapters as i64),
            created_at: Set(now.clone()),
            updated_at: Set(now),
            source_format: Set(book.format.clone()),
            source_name: Set(Some(book.file_name.clone())),
            book_key: Set(Some(new_uid(&tx).await?)),
            ..Default::default()
        };
        let novel_id = novel::Entity::insert(row)
            .exec(&tx)
            .await
            .map_err(db_err)?
            .last_insert_id;
        if let Some(cover) = &book.cover {
            add_picture(&tx, novel_id, COVER_KEY, cover).await?;
        }
        tx.commit().await.map_err(db_err)?;
        Ok(novel_id)
    }

    async fn add_chapters(
        &self,
        novel_id: i64,
        lang: &str,
        chapters: &[ImportChapter],
    ) -> Result<(), AppError> {
        let tx = begin_write(&self.db).await?;
        for c in chapters {
            for (key, picture) in &c.pictures {
                add_picture(&tx, novel_id, key, picture).await?;
            }
            add_chapter(&tx, novel_id, lang, c).await?;
        }
        tx.commit().await.map_err(db_err)
    }

    async fn finish(
        &self,
        novel_id: i64,
        lang: &str,
        title: &str,
        description: &str,
    ) -> Result<(), AppError> {
        let row = novel_translation::ActiveModel {
            novel_id: Set(novel_id),
            lang: Set(lang.into()),
            title: Set(title.into()),
            description: Set(description.into()),
            source: Set("original".into()),
            updated_at: Set(now_iso()),
        };
        novel_translation::Entity::insert(row)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn discard(&self, novel_id: i64) -> Result<(), AppError> {
        novel::Entity::delete_by_id(novel_id)
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::segment;
    use crate::modules::books::SeaOrmBooksRepo;
    use crate::testing::test_db;
    use bennovel_core::modules::books::{BooksRepo, ImportService};
    use bennovel_core::testing::FakeImportSource;
    use sea_orm::{ColumnTrait, PaginatorTrait, QueryFilter};

    #[tokio::test]
    async fn the_service_imports_a_book_through_sea_orm() {
        let db = test_db().await;
        let service = ImportService::new(SeaOrmImportRepo::new(db.clone()));
        let mut source = FakeImportSource::new(&[
            (None, &["Mở đầu", "\u{FFFC}a.png"]),
            (
                Some("Chương 1"),
                &["Ngày xưa có một cô bé.", "\u{FFFC}a.png"],
            ),
        ])
        .with_picture("a.png");
        let id = service
            .import(
                &mut source,
                Some("epub".into()),
                "Tấm Cám.epub",
                &mut |_, _| {},
            )
            .await
            .unwrap();
        let book = SeaOrmBooksRepo::new(db.clone())
            .get(id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(book.title, "Tấm Cám");
        assert_eq!((book.lang.as_str(), book.chapter_count), ("vi", 2));
        assert_eq!(book.format.as_deref(), Some("epub"));
        assert_eq!(book.author, None);
        let blocks = segment::Entity::find()
            .filter(segment::Column::Type.eq("img"))
            .count(&db)
            .await
            .unwrap();
        assert_eq!(blocks, 2);
        let pictures = chapter_image::Entity::find().count(&db).await.unwrap();
        assert_eq!(pictures, 1);
    }

    #[tokio::test]
    async fn a_discarded_book_leaves_nothing() {
        let db = test_db().await;
        let repo = SeaOrmImportRepo::new(db.clone());
        let book = NewBook {
            title: "Sách".into(),
            author: Some("Nguyễn Du".into()),
            lang: "vi".into(),
            chapters: 1,
            format: None,
            file_name: "s.txt".into(),
            cover: Some(Picture {
                mime: "image/png".into(),
                bytes: vec![1],
            }),
        };
        let id = repo.start(&book).await.unwrap();
        let chapter = ImportChapter {
            index: 0,
            number: Some(1.0),
            pages: Some([1, 2]),
            title: "Một".into(),
            words: 1,
            paragraphs: vec!["A.".into()],
            pictures: vec![],
        };
        repo.add_chapters(id, "vi", &[chapter]).await.unwrap();
        // Not listed before its title row.
        assert!(SeaOrmBooksRepo::new(db.clone())
            .list()
            .await
            .unwrap()
            .is_empty());
        repo.discard(id).await.unwrap();
        assert_eq!(chapter::Entity::find().count(&db).await.unwrap(), 0);
        assert_eq!(novel::Entity::find().count(&db).await.unwrap(), 0);
    }
}
