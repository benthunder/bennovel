use sea_orm::entity::prelude::*;

/// A book's own term and the name to use for it in one language (`glossary_entries`).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "glossary_entries")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique_key = "term")]
    pub novel_id: i64,
    #[sea_orm(unique_key = "term")]
    pub term_key: String,
    #[sea_orm(unique_key = "term")]
    pub lang: String,
    pub value: String,
    pub note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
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
    use crate::testing::{seed_book, test_db};
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        let row = ActiveModel {
            novel_id: Set(1),
            term_key: Set("林动".into()),
            lang: Set("vi".into()),
            value: Set("Lâm Động".into()),
            note: Set(None),
            created_at: Set(String::new()),
            updated_at: Set(String::new()),
            ..Default::default()
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(
            Entity::find().one(&db).await.unwrap().unwrap().value,
            "Lâm Động"
        );
    }
}
