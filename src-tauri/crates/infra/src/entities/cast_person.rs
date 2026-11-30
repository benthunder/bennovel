use sea_orm::entity::prelude::*;

/// A character of a book as its translations found them (`cast_people`, local only).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "cast_people")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub novel_id: i64,
    #[sea_orm(primary_key, auto_increment = false)]
    /// As written in the original text.
    pub name: String,
    pub gender: String,
    pub age: String,
    /// The number of the chapter that wrote it last.
    pub chapter: Option<i64>,
    pub updated_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::novel::Entity",
        from = "Column::NovelId",
        to = "super::novel::Column::Id",
        on_delete = "Cascade"
    )]
    Novel,
}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, test_db};
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        let row = ActiveModel {
            novel_id: Set(1),
            name: Set("A".into()),
            gender: Set("male".into()),
            age: Set(String::new()),
            chapter: Set(Some(1)),
            updated_at: Set(1),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().all(&db).await.unwrap().len(), 1);
    }
}
