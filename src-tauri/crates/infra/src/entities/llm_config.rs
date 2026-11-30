use sea_orm::entity::prelude::*;

/// The library's own LLM (`llm_config`, one row, never synced).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "llm_config")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: i64,
    pub provider: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    /// Epoch ms.
    pub updated_at: i64,
    #[sea_orm(default_value = "")]
    pub embed_model: String,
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
            id: Set(1),
            provider: Set("openai".into()),
            base_url: Set("u".into()),
            api_key: Set("k".into()),
            model: Set("m".into()),
            updated_at: Set(1),
            embed_model: Set(String::new()),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().one(&db).await.unwrap().unwrap().model, "m");
    }
}
