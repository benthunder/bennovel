use sea_orm::entity::prelude::*;

/// One block of a chapter's text (`segments`): the original has style '', a translation
/// its language and style. `content` is a JSON array of sentences, or an image key.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "segments")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique_key = "place")]
    pub chapter_id: i64,
    #[sea_orm(unique_key = "place")]
    pub lang: String,
    #[sea_orm(unique_key = "place")]
    pub style: String,
    #[sea_orm(unique_key = "place")]
    pub position: i64,
    /// "text" or "img".
    pub r#type: String,
    pub content: String,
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
    use crate::testing::{seed_book, seed_chapters, seed_segment, test_db};

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 1).await;
        seed_segment(&db, 1, 0, &["Chapter 1"]).await;
        let found = Entity::find().all(&db).await.unwrap();
        assert_eq!(
            (found[0].r#type.as_str(), found[0].lang.as_str()),
            ("text", "en")
        );
    }
}
