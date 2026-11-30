use sea_orm::entity::prelude::*;

/// An entry's description as of a chapter, per language (`wiki_notes`).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "wiki_notes")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub entry_uid: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub lang: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub chapter: i64,
    pub summary: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::wiki_entry::Entity",
        from = "Column::EntryUid",
        to = "super::wiki_entry::Column::Uid",
        on_delete = "Cascade"
    )]
    Entry,
}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use crate::testing::{seed_book, seed_wiki_entry, seed_wiki_note, test_db};
    use sea_orm::EntityTrait;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_wiki_entry(&db, 1, "a", "A", None).await;
        seed_wiki_note(&db, "a", "vi", 2, "s").await;
        let found = super::Entity::find().one(&db).await.unwrap().unwrap();
        assert_eq!((found.chapter, found.summary.as_str()), (2, "s"));
    }
}
