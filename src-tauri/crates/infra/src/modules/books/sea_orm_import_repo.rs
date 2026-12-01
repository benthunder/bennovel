use super::sea_orm_books_repo::SeaOrmBooksRepo;
use crate::entities::{
    cast_address, cast_address_raw, cast_person, chapter, chapter_image,
    chapter_translation as text, novel, novel_translation, reading_history, wiki_entry, wiki_note,
    wiki_relation,
};
use crate::{begin_write, db_err, new_uid, write_blocks};
use bennovel_core::modules::books::{
    ChapterNo, ImportChapter, ImportRepo, NewBook, Picture, COVER_KEY,
};
use bennovel_core::modules::translate::ChapterVersion;
use bennovel_core::shared::{now_iso, unique_slug, AppError};
use sea_orm::sea_query::{Expr, ExprTrait, Query};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder,
    QuerySelect,
};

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

/// Every chapter of `novel_id` from place `from` on, and what points at it by place,
/// moves one place down.
async fn shift_from(db: &impl ConnectionTrait, novel_id: i64, from: i64) -> Result<(), AppError> {
    // why: `unique (novel_id, number)` is checked per row and `number > 0`, so the moved
    // chapters go out of the way first.
    const AWAY: i64 = 1_000_000_000;
    chapter::Entity::update_many()
        .col_expr(
            chapter::Column::Number,
            Expr::col(chapter::Column::Number).add(AWAY + 1),
        )
        .filter(chapter::Column::NovelId.eq(novel_id))
        .filter(chapter::Column::Number.gte(from))
        .exec(db)
        .await
        .map_err(db_err)?;
    chapter::Entity::update_many()
        .col_expr(
            chapter::Column::Number,
            Expr::col(chapter::Column::Number).sub(AWAY),
        )
        .filter(chapter::Column::NovelId.eq(novel_id))
        .filter(chapter::Column::Number.gt(AWAY))
        .exec(db)
        .await
        .map_err(db_err)?;
    macro_rules! shift {
        ($entity:ident, $col:ident, $novel:expr) => {
            $entity::Entity::update_many()
                .col_expr(
                    $entity::Column::$col,
                    Expr::col($entity::Column::$col).add(1),
                )
                .filter($novel)
                .filter($entity::Column::$col.gte(from))
                .exec(db)
                .await
                .map_err(db_err)?;
        };
    }
    shift!(
        wiki_entry,
        FirstChapter,
        wiki_entry::Column::NovelId.eq(novel_id)
    );
    shift!(
        wiki_relation,
        FirstChapter,
        wiki_relation::Column::NovelId.eq(novel_id)
    );
    shift!(
        cast_person,
        Chapter,
        cast_person::Column::NovelId.eq(novel_id)
    );
    shift!(
        cast_address,
        Chapter,
        cast_address::Column::NovelId.eq(novel_id)
    );
    shift!(
        cast_address_raw,
        Chapter,
        cast_address_raw::Column::NovelId.eq(novel_id)
    );
    shift!(
        reading_history,
        ChapterNumber,
        reading_history::Column::NovelId.eq(novel_id)
    );
    let entries = Query::select()
        .column(wiki_entry::Column::Uid)
        .from(wiki_entry::Entity)
        .and_where(wiki_entry::Column::NovelId.eq(novel_id))
        .to_owned();
    shift!(
        wiki_note,
        Chapter,
        wiki_note::Column::EntryUid.in_subquery(entries)
    );
    novel::Entity::update_many()
        .col_expr(
            novel::Column::ChapterCount,
            Expr::col(novel::Column::ChapterCount).add(1),
        )
        .filter(novel::Column::Id.eq(novel_id))
        .exec(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// Adds one chapter at its `index`: its row, its original text row and its blocks.
async fn add_chapter(
    db: &impl ConnectionTrait,
    novel_id: i64,
    lang: &str,
    c: &ImportChapter,
) -> Result<i64, AppError> {
    let now = now_iso();
    let row = chapter::ActiveModel {
        novel_id: Set(novel_id),
        number: Set(c.index as i64 + 1),
        published_at: Set(Some(now.clone())),
        created_at: Set(now.clone()),
        updated_at: Set(now.clone()),
        number_major: Set(c.number.map(|n| n.major)),
        number_minor: Set(c.number.map_or(0, |n| n.minor)),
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
    write_blocks(db, &at, &c.paragraphs).await?;
    Ok(chapter_id)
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

    async fn book_lang(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        novel::Entity::find_by_id(novel_id)
            .select_only()
            .column(novel::Column::OriginalLang)
            .into_tuple()
            .one(&self.db)
            .await
            .map_err(db_err)
    }

    async fn chapter_numbers(&self, novel_id: i64) -> Result<Vec<Option<ChapterNo>>, AppError> {
        Ok(chapter::Entity::find()
            .filter(chapter::Column::NovelId.eq(novel_id))
            .order_by_asc(chapter::Column::Number)
            .all(&self.db)
            .await
            .map_err(db_err)?
            .iter()
            .map(chapter::Model::shown)
            .collect())
    }

    async fn insert_chapter(
        &self,
        novel_id: i64,
        lang: &str,
        c: &ImportChapter,
    ) -> Result<i64, AppError> {
        let tx = begin_write(&self.db).await?;
        shift_from(&tx, novel_id, c.index as i64 + 1).await?;
        for (key, picture) in &c.pictures {
            add_picture(&tx, novel_id, key, picture).await?;
        }
        let id = add_chapter(&tx, novel_id, lang, c).await?;
        tx.commit().await.map_err(db_err)?;
        Ok(id)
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
    async fn an_added_chapter_moves_the_later_ones_and_what_points_at_them() {
        let db = test_db().await;
        let service = ImportService::new(SeaOrmImportRepo::new(db.clone()));
        let mut book = FakeImportSource::new(&[
            (Some("Chương 1"), &["Một."][..]),
            (Some("Chương 2"), &["Hai."][..]),
        ]);
        let id = service
            .import(&mut book, None, "Truyện.txt", &mut |_, _| {})
            .await
            .unwrap();
        crate::testing::seed_wiki_entry(&db, id, "e", "林动", Some(2)).await;
        let mut file = FakeImportSource::new(&[(Some("Ngoại truyện"), &["Thêm."][..])]);
        let no = ChapterNo::parse("1.2").unwrap();
        let added = service.add_chapter(id, no, None, &mut file).await.unwrap();
        let repo = SeaOrmImportRepo::new(db.clone());
        let shown: Vec<_> = repo.chapter_numbers(id).await.unwrap();
        assert_eq!(shown, vec![None, Some(no), None]);
        let row = chapter::Entity::find_by_id(added)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.number, 2);
        let entry = wiki_entry::Entity::find().one(&db).await.unwrap().unwrap();
        assert_eq!(entry.first_chapter, Some(3));
        let book = SeaOrmBooksRepo::new(db.clone())
            .get(id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(book.chapter_count, 3);
        let taken = service.add_chapter(id, no, None, &mut file).await;
        assert!(taken.is_err());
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
            number: Some(ChapterNo::new(1, 0)),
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
