use crate::db_err;
use crate::entities::{novel, rule_list};
use bennovel_core::modules::replace_rules::ReplaceRulesRepo;
use bennovel_core::shared::AppError;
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
            .await
            .map_err(db_err)?;
        Ok(key.flatten())
    }

    async fn find(&self, scope: &str, key: &str, lang: &str) -> Result<Option<String>, AppError> {
        let id = (scope.to_string(), key.to_string(), lang.to_string());
        let row = rule_list::Entity::find_by_id(id)
            .one(&self.db)
            .await
            .map_err(db_err)?;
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
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, test_db};
    use bennovel_core::modules::replace_rules::{ReplaceRulesService, Rule};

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

    #[tokio::test]
    async fn the_service_saves_and_reads_through_sea_orm() {
        let db = test_db().await;
        seed_book(&db, 5, "k5").await;
        let service = ReplaceRulesService::new(SeaOrmReplaceRulesRepo::new(db));
        let rules = vec![Rule {
            find: "Lin".into(),
            replace: "Lâm".into(),
        }];
        service.set(5, "vi", &rules).await.unwrap();
        assert_eq!(service.get(5, "vi").await.unwrap(), Some(rules));
    }
}
