use crate::db_err;
use crate::entities::sync_state;
use bennovel_core::shared::AppError;
use sea_orm::sea_query::OnConflict;
use sea_orm::ActiveValue::Set;
use sea_orm::{ConnectionTrait, EntityTrait};

/// A local value kept under `key` (`sync_state`).
pub async fn get_state(db: &impl ConnectionTrait, key: &str) -> Result<Option<String>, AppError> {
    let row = sync_state::Entity::find_by_id(key)
        .one(db)
        .await
        .map_err(db_err)?;
    Ok(row.map(|r| r.value))
}

/// Keeps `value` under `key`, over the one there.
pub async fn set_state(db: &impl ConnectionTrait, key: &str, value: &str) -> Result<(), AppError> {
    let row = sync_state::ActiveModel {
        key: Set(key.to_string()),
        value: Set(value.to_string()),
    };
    let upsert = OnConflict::column(sync_state::Column::Key)
        .update_column(sync_state::Column::Value)
        .to_owned();
    sync_state::Entity::insert(row)
        .on_conflict(upsert)
        .exec_without_returning(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_db;

    #[tokio::test]
    async fn keeps_the_last_value() {
        let db = test_db().await;
        assert_eq!(get_state(&db, "k").await.unwrap(), None);
        set_state(&db, "k", "1").await.unwrap();
        set_state(&db, "k", "2").await.unwrap();
        assert_eq!(get_state(&db, "k").await.unwrap().as_deref(), Some("2"));
    }
}
