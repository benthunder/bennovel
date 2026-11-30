use crate::entities::{author, novel, novel_translation};
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait};

const SEEDED_AT: &str = "2026-01-01T00:00:00.000Z";

/// Inserts an imported book `id` with `book_key`, author "A" (id 1) and title "Book {id}" in vi.
pub async fn seed_book(db: &DatabaseConnection, id: i64, book_key: &str) {
    let writer = author::ActiveModel {
        id: Set(1),
        slug: Set("a".into()),
        name: Set("A".into()),
        created_at: Set(SEEDED_AT.into()),
    };
    author::Entity::insert(writer)
        .on_conflict_do_nothing()
        .exec_without_returning(db)
        .await
        .expect("seed author");
    let book = novel::ActiveModel {
        id: Set(id),
        slug: Set(format!("book-{id}")),
        author_id: Set(1),
        category_slug: Set(None),
        original_lang: Set("vi".into()),
        status: Set("completed".into()),
        published_year: Set(None),
        cover_url: Set(None),
        cover_palette: Set(None),
        chapter_count: Set(0),
        created_at: Set(SEEDED_AT.into()),
        updated_at: Set(SEEDED_AT.into()),
        source_format: Set(None),
        source_name: Set(None),
        book_key: Set(Some(book_key.into())),
    };
    novel::Entity::insert(book)
        .exec_without_returning(db)
        .await
        .expect("seed book");
    let title = novel_translation::ActiveModel {
        novel_id: Set(id),
        lang: Set("vi".into()),
        title: Set(format!("Book {id}")),
        description: Set(String::new()),
        source: Set("original".into()),
        updated_at: Set(SEEDED_AT.into()),
    };
    novel_translation::Entity::insert(title)
        .exec_without_returning(db)
        .await
        .expect("seed title");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_db;

    #[tokio::test]
    async fn seeds_books_sharing_one_author() {
        let db = test_db().await;
        seed_book(&db, 1, "a").await;
        seed_book(&db, 2, "b").await;
        assert_eq!(novel::Entity::find().all(&db).await.unwrap().len(), 2);
        assert_eq!(author::Entity::find().all(&db).await.unwrap().len(), 1);
    }
}
