use sea_orm::entity::prelude::*;

/// A book's title and description in one language (`novel_translations`).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "novel_translations")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub novel_id: i64,
    #[sea_orm(primary_key, auto_increment = false)]
    pub lang: String,
    pub title: String,
    pub description: String,
    pub source: String,
    pub updated_at: String,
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

    #[tokio::test]
    async fn reads_the_seeded_title() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        let t = Entity::find_by_id((1, "vi".to_string()))
            .one(&db)
            .await
            .unwrap();
        assert_eq!(t.unwrap().title, "Book 1");
    }
}
