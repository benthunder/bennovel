use sea_orm::entity::prelude::*;

/// A book's wiki settings (`wiki_books`); no row means the defaults.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "wiki_books")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub novel_id: i64,
    /// Translating updates the wiki.
    pub auto: bool,
    pub last_error: Option<String>,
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
            auto: Set(false),
            last_error: Set(Some("x".into())),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        let found = Entity::find_by_id(1).one(&db).await.unwrap().unwrap();
        assert!(!found.auto);
    }
}
