use crate::entities::novel;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait};

/// Inserts an imported book `id` with `book_key`.
pub async fn seed_book(db: &DatabaseConnection, id: i64, book_key: &str) {
    let row = novel::ActiveModel {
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
        created_at: Set("2026-01-01T00:00:00.000Z".into()),
        updated_at: Set("2026-01-01T00:00:00.000Z".into()),
        source_format: Set(None),
        source_name: Set(None),
        book_key: Set(Some(book_key.into())),
    };
    novel::Entity::insert(row)
        .exec_without_returning(db)
        .await
        .expect("seed book");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_db;

    #[tokio::test]
    async fn seeds_books() {
        let db = test_db().await;
        seed_book(&db, 1, "a").await;
        seed_book(&db, 2, "b").await;
        assert_eq!(novel::Entity::find().all(&db).await.unwrap().len(), 2);
    }
}
