use sea_orm::entity::prelude::*;

/// What the genre terms file was built from (`genre_terms_meta`): version, data hash.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "genre_terms_meta")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub key: String,
    pub value: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::genre_terms_db;
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = genre_terms_db().await;
        let row = ActiveModel {
            key: Set("version".into()),
            value: Set("1".into()),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().all(&db).await.unwrap().len(), 1);
    }
}
