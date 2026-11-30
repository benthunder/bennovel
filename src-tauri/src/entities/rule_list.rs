use sea_orm::entity::prelude::*;

/// A replace-rule list (`rule_lists`): JSON `rules` per (scope, key, lang).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "rule_lists")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub scope: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub key: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub lang: String,
    pub rules: String,
    /// Epoch ms.
    pub updated_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::testing::test_db;
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        let row = ActiveModel {
            scope: Set("book".into()),
            key: Set("k".into()),
            lang: Set("vi".into()),
            rules: Set("[]".into()),
            updated_at: Set(1),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        let found = Entity::find_by_id(("book".to_string(), "k".to_string(), "vi".to_string()))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.rules, "[]");
    }
}
