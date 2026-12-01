use sea_orm::entity::prelude::*;

/// A book author (`authors`); slug "unknown" is the shared row for books without one.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "authors")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub created_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, test_db};

    #[tokio::test]
    async fn reads_the_seeded_author() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        let author = Entity::find_by_id(1).one(&db).await.unwrap().unwrap();
        assert_eq!(author.name, "A");
    }
}
