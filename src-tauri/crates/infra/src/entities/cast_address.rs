use sea_orm::entity::prelude::*;

/// How one character speaks to another in a translation (local only).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "cast_address")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub novel_id: i64,
    #[sea_orm(primary_key, auto_increment = false)]
    pub lang: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub from_name: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub to_name: String,
    pub self_term: String,
    pub other_term: String,
    pub chapter: Option<i64>,
    pub updated_at: i64,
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
        seed_book(&db, 1, "k").await;
        let row = ActiveModel {
            novel_id: Set(1),
            lang: Set("vi".into()),
            from_name: Set("A".into()),
            to_name: Set("B".into()),
            self_term: Set("ta".into()),
            other_term: Set("nàng".into()),
            chapter: Set(None),
            updated_at: Set(1),
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().all(&db).await.unwrap().len(), 1);
    }
}
