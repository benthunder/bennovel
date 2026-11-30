use sea_orm::entity::prelude::*;

/// A chapter's text in one language (`chapter_translations`): the original, a human
/// translation, or an AI one (with its style). The blocks are in `segments`; `content`
/// holds text from before segments.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "chapter_translations")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique_key = "version")]
    pub chapter_id: i64,
    #[sea_orm(unique_key = "version")]
    pub lang: String,
    /// Set only for an AI text.
    #[sea_orm(unique_key = "version")]
    pub style: Option<String>,
    /// "original", "human" or "ai".
    pub source: String,
    /// "draft" or "published".
    pub state: String,
    pub title: String,
    pub content: String,
    pub word_count: i64,
    pub model: Option<String>,
    pub created_at: String,
    pub updated_at: String,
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
    use crate::testing::{seed_book, seed_chapter_text, seed_chapters, test_db};

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 1).await;
        seed_chapter_text(&db, 1, "vi", Some("natural"), "published").await;
        let found = Entity::find().one(&db).await.unwrap().unwrap();
        assert_eq!(found.style.as_deref(), Some("natural"));
    }
}
