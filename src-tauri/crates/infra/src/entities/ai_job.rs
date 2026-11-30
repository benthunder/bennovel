use sea_orm::entity::prelude::*;

/// One chapter in the AI translation queue (`ai_jobs`, local only).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "ai_jobs")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub novel_id: i64,
    #[sea_orm(unique_key = "job")]
    pub chapter_id: i64,
    #[sea_orm(unique_key = "job")]
    pub lang: String,
    #[sea_orm(unique_key = "job")]
    pub style: String,
    pub glossary: bool,
    /// queued, running, paused, done or failed.
    pub status: String,
    pub error: Option<String>,
    /// Epoch ms the request came.
    pub created_at: i64,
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
    #[sea_orm(
        belongs_to = "super::chapter::Entity",
        from = "Column::ChapterId",
        to = "super::chapter::Column::Id",
        on_delete = "Cascade"
    )]
    Chapter,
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
            lang: Set("vi".into()),
            style: Set("natural".into()),
            glossary: Set(true),
            status: Set("queued".into()),
            error: Set(None),
            created_at: Set(1),
            ..Default::default()
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(
            Entity::find().one(&db).await.unwrap().unwrap().status,
            "queued"
        );
    }
}
