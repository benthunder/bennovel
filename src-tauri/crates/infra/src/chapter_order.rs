use crate::db_err;
use crate::entities::chapter;
use bennovel_core::shared::AppError;
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect};

/// A book's chapter ids in reading order.
pub async fn chapter_ids(db: &impl ConnectionTrait, novel_id: i64) -> Result<Vec<i64>, AppError> {
    chapter::Entity::find()
        .select_only()
        .column(chapter::Column::Id)
        .filter(chapter::Column::NovelId.eq(novel_id))
        .order_by_asc(chapter::Column::Number)
        .into_tuple()
        .all(db)
        .await
        .map_err(db_err)
}

/// The id of a book's chapter at `index` (0-based reading order).
pub async fn chapter_at(
    db: &impl ConnectionTrait,
    novel_id: i64,
    index: usize,
) -> Result<Option<i64>, AppError> {
    chapter::Entity::find()
        .select_only()
        .column(chapter::Column::Id)
        .filter(chapter::Column::NovelId.eq(novel_id))
        .order_by_asc(chapter::Column::Number)
        .offset(index as u64)
        .into_tuple()
        .one(db)
        .await
        .map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};

    #[tokio::test]
    async fn reads_chapters_in_reading_order() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 3).await;
        assert_eq!(chapter_ids(&db, 1).await.unwrap(), vec![1, 2, 3]);
        assert_eq!(chapter_at(&db, 1, 1).await.unwrap(), Some(2));
        assert_eq!(chapter_at(&db, 1, 3).await.unwrap(), None);
    }
}
