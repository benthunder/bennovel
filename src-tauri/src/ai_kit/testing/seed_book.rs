use sea_orm::{ConnectionTrait, DatabaseConnection, Statement};

/// Inserts an imported book `id` with `book_key` (and its author).
pub async fn seed_book(db: &DatabaseConnection, id: i64, book_key: &str) {
    let sql = format!(
        "insert or ignore into authors (id, slug, name) values (1, 'a', 'A');
         insert into novels (id, slug, author_id, original_lang, book_key)
         values ({id}, 'book-{id}', 1, 'vi', '{book_key}');"
    );
    db.execute_raw(Statement::from_string(db.get_database_backend(), sql))
        .await
        .expect("seed book");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::testing::test_db;
    use crate::entities::novel;
    use sea_orm::EntityTrait;

    #[tokio::test]
    async fn seeds_books_sharing_one_author() {
        let db = test_db().await;
        seed_book(&db, 1, "a").await;
        seed_book(&db, 2, "b").await;
        assert_eq!(novel::Entity::find().all(&db).await.unwrap().len(), 2);
    }
}
