use sea_orm::entity::prelude::*;

/// One source spelling of a shared genre term and its name in one target language
/// (`genre_terms`, in the genre terms file, not the library).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "genre_terms")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique_key = "term")]
    pub genre: String,
    #[sea_orm(unique_key = "term")]
    pub term: String,
    /// The script of the spelling: zh, ko, ja, vi (any Latin script) or en.
    pub src: String,
    pub kind: String,
    #[sea_orm(unique_key = "term")]
    pub lang: String,
    pub value: String,
    pub note: Option<String>,
    /// The TSV file it came from.
    pub file: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::genre_terms_db;
    use sea_orm::ActiveValue::Set;

    #[tokio::test]
    async fn round_trips_a_row() {
        let db = genre_terms_db().await;
        let row = ActiveModel {
            genre: Set("wuxia".into()),
            term: Set("师兄".into()),
            src: Set("zh".into()),
            kind: Set("term".into()),
            lang: Set("vi".into()),
            value: Set("sư huynh".into()),
            note: Set(None),
            file: Set("wuxia/terms.tsv".into()),
            ..Default::default()
        };
        Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(Entity::find().all(&db).await.unwrap().len(), 1);
    }
}
