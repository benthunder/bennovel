use sea_orm::entity::prelude::*;

/// How a kind of organisation is called by the end of its name (`genre_org_suffixes`,
/// in the genre terms file). Several spellings in a column are split by `|`.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "genre_org_suffixes")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub vi: String,
    pub en: String,
    pub zh: String,
    pub ko: String,
    pub ja: String,
    pub meaning: String,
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
            vi: Set("phái".into()),
            en: Set("Sect".into()),
            zh: Set("派".into()),
            ko: Set("파".into()),
            ja: Set("派".into()),
            meaning: Set("m".into()),
            ..Default::default()
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().all(&db).await.unwrap().len(), 1);
    }
}
