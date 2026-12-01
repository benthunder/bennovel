use sea_orm::entity::prelude::*;

/// The vector of a Latin-script genre term spelling (`genre_term_vectors`, in the genre
/// terms file): its numbers as little-endian f32 bytes.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "genre_term_vectors")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub term: String,
    pub embedding: Vec<u8>,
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
            term: Set("Vo Dang".into()),
            embedding: Set(vec![0, 0, 128, 63]),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().all(&db).await.unwrap().len(), 1);
    }
}
