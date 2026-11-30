use sea_orm::entity::prelude::*;

/// A link between two wiki entries (`wiki_relations`); `labels` is JSON per language.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "wiki_relations")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique)]
    pub uid: String,
    pub novel_id: i64,
    #[sea_orm(unique_key = "link")]
    pub from_uid: String,
    #[sea_orm(unique_key = "link")]
    pub to_uid: String,
    #[sea_orm(unique_key = "link")]
    pub kind: String,
    pub note: String,
    pub first_chapter: Option<i64>,
    pub deleted: bool,
    /// Epoch ms.
    pub updated_at: i64,
    pub labels: String,
    pub embedding: Option<Vec<u8>>,
    pub model: Option<String>,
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
        belongs_to = "super::wiki_entry::Entity",
        from = "Column::FromUid",
        to = "super::wiki_entry::Column::Uid",
        on_delete = "Cascade"
    )]
    From,
    #[sea_orm(
        belongs_to = "super::wiki_entry::Entity",
        from = "Column::ToUid",
        to = "super::wiki_entry::Column::Uid",
        on_delete = "Cascade"
    )]
    To,
}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use crate::testing::{seed_book, seed_wiki_entry, seed_wiki_relation, test_db};
    use sea_orm::EntityTrait;

    #[tokio::test]
    async fn goes_with_its_entry() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_wiki_entry(&db, 1, "a", "A", None).await;
        seed_wiki_entry(&db, 1, "b", "B", None).await;
        seed_wiki_relation(&db, 1, "ab", "a", "b", None).await;
        super::super::wiki_entry::Entity::delete_many()
            .exec(&db)
            .await
            .unwrap();
        assert!(super::Entity::find().all(&db).await.unwrap().is_empty());
    }
}
