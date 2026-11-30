use sea_orm::entity::prelude::*;

/// A book's wiki entry (`wiki_entries`). JSON columns: `names`, `summaries` (objects
/// per language), `aliases`, `blocked` (arrays), `meta`. Removed rows stay for sync.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "wiki_entries")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique)]
    pub uid: String,
    #[sea_orm(unique_key = "book_name")]
    pub novel_id: i64,
    pub kind: String,
    #[sea_orm(unique_key = "book_name")]
    pub name: String,
    pub names: String,
    pub aliases: String,
    /// Legacy single description, before `summaries`.
    pub summary: String,
    pub summaries: String,
    pub rank: Option<i64>,
    pub first_chapter: Option<i64>,
    /// "ai" or "user".
    pub source: String,
    pub deleted: bool,
    /// Epoch ms.
    pub updated_at: i64,
    pub meta: String,
    pub blocked: String,
    pub lang_source: String,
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
    use crate::testing::{seed_book, seed_wiki_entry, test_db};
    use sea_orm::EntityTrait;

    #[tokio::test]
    async fn one_name_per_book() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_wiki_entry(&db, 1, "a", "Lin", None).await;
        let again = super::Entity::insert(crate::testing::wiki_entry_row(1, "b", "Lin", None))
            .exec(&db)
            .await;
        assert!(again.is_err());
    }
}
