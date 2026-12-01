use bennovel_core::modules::books::ChapterNo;
use sea_orm::entity::prelude::*;

/// A chapter of a book (`chapters`); `number` is the reading order, 1-based.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "chapters")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub novel_id: i64,
    pub number: i64,
    pub published_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// The number to show ("Chương 1.2" is 1 and 2), when the book has one.
    pub number_major: Option<i64>,
    pub number_minor: i64,
    pub page_from: Option<i64>,
    pub page_to: Option<i64>,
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

impl Model {
    /// The number the book shows for it.
    pub fn shown(&self) -> Option<ChapterNo> {
        self.number_major
            .map(|m| ChapterNo::new(m, self.number_minor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};

    #[tokio::test]
    async fn reads_seeded_chapters_in_order() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        seed_chapters(&db, 1, 3).await;
        let numbers: Vec<i64> = Entity::find()
            .filter(Column::NovelId.eq(1))
            .all(&db)
            .await
            .unwrap()
            .iter()
            .map(|c| c.number)
            .collect();
        assert_eq!(numbers, vec![1, 2, 3]);
    }

    #[test]
    fn shows_major_and_minor() {
        let c = Model {
            id: 1,
            novel_id: 1,
            number: 2,
            published_at: None,
            created_at: String::new(),
            updated_at: String::new(),
            number_major: Some(1),
            number_minor: 2,
            page_from: None,
            page_to: None,
        };
        assert_eq!(c.shown().map(|n| n.to_string()).as_deref(), Some("1.2"));
        assert_eq!(
            Model {
                number_major: None,
                ..c
            }
            .shown(),
            None
        );
    }
}
