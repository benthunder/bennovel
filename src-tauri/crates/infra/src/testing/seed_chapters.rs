use crate::entities::{chapter, novel};
use sea_orm::ActiveValue::Set;
use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait};

/// Adds chapters 1..=count to book `novel_id` (ids from the database) and counts them.
pub async fn seed_chapters(db: &DatabaseConnection, novel_id: i64, count: i64) {
    let rows = (1..=count).map(|number| chapter::ActiveModel {
        novel_id: Set(novel_id),
        number: Set(number),
        published_at: Set(None),
        created_at: Set(String::new()),
        updated_at: Set(String::new()),
        number_major: Set(None),
        number_minor: Set(0),
        page_from: Set(None),
        page_to: Set(None),
        ..Default::default()
    });
    chapter::Entity::insert_many(rows)
        .exec_without_returning(db)
        .await
        .expect("seed chapters");
    let book = novel::ActiveModel {
        id: Set(novel_id),
        chapter_count: Set(count),
        ..Default::default()
    };
    book.update(db).await.expect("count chapters");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, test_db};

    #[tokio::test]
    async fn adds_the_chapters_and_counts_them() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        seed_chapters(&db, 1, 4).await;
        let book = novel::Entity::find_by_id(1)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(book.chapter_count, 4);
        assert_eq!(chapter::Entity::find().all(&db).await.unwrap().len(), 4);
    }
}
