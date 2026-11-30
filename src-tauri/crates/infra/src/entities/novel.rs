use sea_orm::entity::prelude::*;

/// An imported book (`novels`).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "novels")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub slug: String,
    pub author_id: i64,
    pub category_slug: Option<String>,
    pub original_lang: String,
    pub status: String,
    pub published_year: Option<i32>,
    pub cover_url: Option<String>,
    pub cover_palette: Option<String>,
    pub chapter_count: i64,
    pub created_at: String,
    pub updated_at: String,
    pub source_format: Option<String>,
    pub source_name: Option<String>,
    /// Same on every device, unlike `id`.
    pub book_key: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::author::Entity",
        from = "Column::AuthorId",
        to = "super::author::Column::Id"
    )]
    Author,
    #[sea_orm(has_many = "super::novel_translation::Entity")]
    Translation,
    #[sea_orm(has_one = "super::reading_history::Entity")]
    History,
}

impl Related<super::author::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Author.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, test_db};

    #[tokio::test]
    async fn reads_back_a_seeded_book() {
        let db = test_db().await;
        seed_book(&db, 5, "k5").await;
        let novel = Entity::find_by_id(5).one(&db).await.unwrap().unwrap();
        assert_eq!(novel.book_key.as_deref(), Some("k5"));
        assert_eq!(novel.status, "completed");
    }
}
