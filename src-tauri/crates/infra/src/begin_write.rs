use crate::db_err;
use bennovel_core::shared::AppError;
use sea_orm::{
    DatabaseConnection, DatabaseTransaction, SqliteTransactionMode, TransactionOptions,
    TransactionTrait,
};

/// A write transaction that takes the lock when it begins.
// why: a deferred one that reads first fails at once with SQLITE_BUSY when it later
// writes while another connection holds the lock (WAL), instead of waiting.
pub async fn begin_write(db: &DatabaseConnection) -> Result<DatabaseTransaction, AppError> {
    db.begin_with_options(TransactionOptions {
        sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
        ..Default::default()
    })
    .await
    .map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::tombstone;
    use crate::testing::test_db;
    use sea_orm::ActiveValue::Set;
    use sea_orm::EntityTrait;

    async fn write(tx: &DatabaseTransaction) {
        let row = tombstone::ActiveModel {
            kind: Set("book".into()),
            key: Set("k".into()),
            deleted_at: Set(1),
        };
        tombstone::Entity::insert(row)
            .exec_without_returning(tx)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn commits_what_was_written() {
        let db = test_db().await;
        let tx = begin_write(&db).await.unwrap();
        write(&tx).await;
        tx.commit().await.unwrap();
        assert_eq!(tombstone::Entity::find().all(&db).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn rolls_back_when_dropped() {
        let db = test_db().await;
        let tx = begin_write(&db).await.unwrap();
        write(&tx).await;
        drop(tx);
        assert!(tombstone::Entity::find().all(&db).await.unwrap().is_empty());
    }
}
