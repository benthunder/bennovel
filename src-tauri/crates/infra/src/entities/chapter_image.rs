use sea_orm::entity::prelude::*;

/// A picture of an imported book (`chapter_images`); key ":cover" is its cover.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "chapter_images")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub novel_id: i64,
    #[sea_orm(primary_key, auto_increment = false)]
    pub key: String,
    pub mime: String,
    pub data: Vec<u8>,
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

impl Related<super::novel::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Novel.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, test_db};
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_picture() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        let row = ActiveModel {
            novel_id: Set(1),
            key: Set(":cover".into()),
            mime: Set("image/png".into()),
            data: Set(vec![1, 2]),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        let found = Entity::find_by_id((1, ":cover".to_string()))
            .one(&db)
            .await
            .unwrap();
        assert_eq!(found.unwrap().data, vec![1, 2]);
    }
}
