use sea_orm::entity::prelude::*;

/// One block of a book's AI merge run (`wiki_merge_blocks`, local only).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "wiki_merge_blocks")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub novel_id: i64,
    #[sea_orm(primary_key, auto_increment = false)]
    pub idx: i64,
    /// The entries asked about, a JSON list of uids.
    pub uids: String,
    /// queued, running, done, failed or paused.
    pub status: String,
    /// The AI's answers (JSON `MergeAnswer` list) once done.
    pub groups: Option<String>,
    pub error: Option<String>,
    /// Epoch ms.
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
            idx: Set(0),
            uids: Set("[\"a\"]".into()),
            status: Set("queued".into()),
            groups: Set(None),
            error: Set(None),
            created_at: Set(1),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().all(&db).await.unwrap()[0].status, "queued");
    }
}
