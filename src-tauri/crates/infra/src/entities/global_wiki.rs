use sea_orm::entity::prelude::*;

/// A row of the user's global wiki (`global_wiki`). Removed rows stay (`deleted`) for
/// sync. `embedding` / `model` are the source's vector, made by the translator.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "global_wiki")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique)]
    pub uid: String,
    #[sea_orm(unique_key = "pair")]
    pub source: String,
    pub dest: String,
    #[sea_orm(unique_key = "pair")]
    pub lang_source: String,
    #[sea_orm(unique_key = "pair")]
    pub lang_dest: String,
    #[sea_orm(column_name = "type")]
    pub kind: String,
    pub extra_info: String,
    pub model: Option<String>,
    pub embedding: Option<Vec<u8>>,
    pub deleted: bool,
    /// Epoch ms.
    pub updated_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_db;
    use sea_orm::ActiveValue::Set;

    fn row(uid: &str, lang_dest: &str) -> ActiveModel {
        ActiveModel {
            uid: Set(uid.into()),
            source: Set("Wudang".into()),
            dest: Set("Võ Đang".into()),
            lang_source: Set("en".into()),
            lang_dest: Set(lang_dest.into()),
            kind: Set("faction".into()),
            extra_info: Set(String::new()),
            model: Set(None),
            embedding: Set(None),
            deleted: Set(false),
            updated_at: Set(1),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn one_row_per_source_and_language_pair() {
        let db = test_db().await;
        Entity::insert(row("a", "vi")).exec(&db).await.unwrap();
        Entity::insert(row("b", "en")).exec(&db).await.unwrap();
        assert!(Entity::insert(row("c", "vi")).exec(&db).await.is_err());
        let found = Entity::find()
            .filter(Column::Uid.eq("a"))
            .one(&db)
            .await
            .unwrap();
        assert_eq!(found.unwrap().kind, "faction");
    }
}
