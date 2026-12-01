use sea_orm::entity::prelude::*;

/// A book's genre and the user's own instructions for its prompts (`ai_book_prefs`).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "ai_book_prefs")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub novel_id: i64,
    pub genre: String,
    pub instructions: String,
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
    async fn round_trips_a_row() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        let row = ActiveModel {
            novel_id: Set(1),
            genre: Set("xianxia".into()),
            instructions: Set("x".into()),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        let found = Entity::find_by_id(1).one(&db).await.unwrap().unwrap();
        assert_eq!(found.genre, "xianxia");
    }
}
