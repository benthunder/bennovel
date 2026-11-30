use sea_orm::entity::prelude::*;

/// A reply kept for one part of a chapter being translated (`ai_parts`).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "ai_parts")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub chapter_id: i64,
    #[sea_orm(primary_key, auto_increment = false)]
    pub lang: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub style: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub part: String,
    pub reply: String,
    pub created_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::chapter::Entity",
        from = "Column::ChapterId",
        to = "super::chapter::Column::Id",
        on_delete = "Cascade"
    )]
    Chapter,
}

impl Related<super::chapter::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Chapter.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 1).await;
        let row = ActiveModel {
            chapter_id: Set(1),
            lang: Set("vi".into()),
            style: Set("natural".into()),
            part: Set("p".into()),
            reply: Set("r".into()),
            created_at: Set(1),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().one(&db).await.unwrap().unwrap().reply, "r");
    }
}
