use crate::entities::{novel, rule_list};
use crate::modules::replace_rules::ReplaceRulesRepo;
use crate::shared::AppError;
use sea_orm::sea_query::OnConflict;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait, QuerySelect};

/// `ReplaceRulesRepo` on the library file through SeaORM.
pub struct SeaOrmReplaceRulesRepo {
    db: DatabaseConnection,
}

impl SeaOrmReplaceRulesRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

impl ReplaceRulesRepo for SeaOrmReplaceRulesRepo {
    async fn book_key(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        let key: Option<Option<String>> = novel::Entity::find_by_id(novel_id)
            .select_only()
            .column(novel::Column::BookKey)
            .into_tuple()
            .one(&self.db)
            .await?;
        Ok(key.flatten())
    }

    async fn find(&self, scope: &str, key: &str, lang: &str) -> Result<Option<String>, AppError> {
        let id = (scope.to_string(), key.to_string(), lang.to_string());
        let row = rule_list::Entity::find_by_id(id).one(&self.db).await?;
        Ok(row.map(|r| r.rules))
    }

    async fn save(
        &self,
        scope: &str,
        key: &str,
        lang: &str,
        rules: &str,
        updated_at: i64,
    ) -> Result<(), AppError> {
        let row = rule_list::ActiveModel {
            scope: Set(scope.to_string()),
            key: Set(key.to_string()),
            lang: Set(lang.to_string()),
            rules: Set(rules.to_string()),
            updated_at: Set(updated_at),
        };
        let upsert = OnConflict::columns([
            rule_list::Column::Scope,
            rule_list::Column::Key,
            rule_list::Column::Lang,
        ])
        .update_columns([rule_list::Column::Rules, rule_list::Column::UpdatedAt])
        .to_owned();
        rule_list::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(&self.db)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::testing::{seed_book, test_db};

    #[tokio::test]
    async fn save_replaces_the_list_of_the_same_key() {
        let repo = SeaOrmReplaceRulesRepo::new(test_db().await);
        repo.save("book", "k", "vi", "[1]", 1).await.unwrap();
        repo.save("book", "k", "vi", "[2]", 2).await.unwrap();
        assert_eq!(
            repo.find("book", "k", "vi").await.unwrap().as_deref(),
            Some("[2]")
        );
        assert_eq!(repo.find("book", "k", "en").await.unwrap(), None);
    }

    #[tokio::test]
    async fn book_key_is_none_for_a_missing_book() {
        let db = test_db().await;
        seed_book(&db, 5, "k5").await;
        let repo = SeaOrmReplaceRulesRepo::new(db);
        assert_eq!(repo.book_key(5).await.unwrap().as_deref(), Some("k5"));
        assert_eq!(repo.book_key(6).await.unwrap(), None);
    }
}
