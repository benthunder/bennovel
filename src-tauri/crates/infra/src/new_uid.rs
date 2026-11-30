use crate::db_err;
use bennovel_core::shared::AppError;
use sea_orm::{ConnectionTrait, Statement};

/// A new random uid (32 lower-case hex chars).
// why: raw SQL, SeaORM has no randomblob(); keeps the legacy uid format.
pub async fn new_uid(db: &impl ConnectionTrait) -> Result<String, AppError> {
    let sql = "select lower(hex(randomblob(16))) as uid";
    let row = db
        .query_one_raw(Statement::from_string(db.get_database_backend(), sql))
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::Db("no uid".into()))?;
    row.try_get("", "uid").map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_db;

    #[tokio::test]
    async fn makes_distinct_hex_uids() {
        let db = test_db().await;
        let a = new_uid(&db).await.unwrap();
        let b = new_uid(&db).await.unwrap();
        assert_eq!(a.len(), 32);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_ne!(a, b);
    }
}
