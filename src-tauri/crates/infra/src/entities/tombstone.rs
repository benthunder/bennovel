use sea_orm::entity::prelude::*;

/// Something deleted on this device (`tombstones`), so a sync doesn't bring it back.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "tombstones")]
pub struct Model {
    /// "fav", "history" or "book".
    #[sea_orm(primary_key, auto_increment = false)]
    pub kind: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub key: String,
    /// Epoch ms.
    pub deleted_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_db;
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        let row = ActiveModel {
            kind: Set("book".into()),
            key: Set("k".into()),
            deleted_at: Set(5),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        let found = Entity::find_by_id(("book".to_string(), "k".to_string()))
            .one(&db)
            .await
            .unwrap();
        assert_eq!(found.unwrap().deleted_at, 5);
    }
}
