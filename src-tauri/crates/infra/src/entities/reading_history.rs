use sea_orm::entity::prelude::*;

/// Where the reader stopped in a book (`reading_history`), one row per book.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "reading_history")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub novel_id: i64,
    pub chapter_id: i64,
    pub chapter_number: i64,
    pub lang: String,
    /// Scroll position inside the chapter, 0..1.
    pub progress: f64,
    pub last_read_at: String,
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
    use crate::testing::{seed_book, seed_chapters, test_db};
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        seed_chapters(&db, 1, 1).await;
        let row = ActiveModel {
            novel_id: Set(1),
            chapter_id: Set(1),
            chapter_number: Set(1),
            lang: Set("vi".into()),
            progress: Set(0.5),
            last_read_at: Set("t".into()),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        let found = Entity::find_by_id(1).one(&db).await.unwrap().unwrap();
        assert_eq!(found.progress, 0.5);
    }
}
