use crate::db_err;
use crate::entities::llm_config;
use bennovel_core::modules::llm::{LlmConfig, LlmConfigRepo};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::OnConflict;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait};

/// `LlmConfigRepo` on the library file through SeaORM.
pub struct SeaOrmLlmConfigRepo {
    db: DatabaseConnection,
}

impl SeaOrmLlmConfigRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

impl LlmConfigRepo for SeaOrmLlmConfigRepo {
    async fn load(&self) -> Result<Option<LlmConfig>, AppError> {
        let row = llm_config::Entity::find_by_id(1)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(|r| LlmConfig {
            provider: r.provider,
            base_url: r.base_url,
            api_key: r.api_key,
            model: r.model,
        }))
    }

    async fn save(&self, config: Option<&LlmConfig>, now: i64) -> Result<(), AppError> {
        let Some(c) = config else {
            llm_config::Entity::delete_many()
                .exec(&self.db)
                .await
                .map_err(db_err)?;
            return Ok(());
        };
        let row = llm_config::ActiveModel {
            id: Set(1),
            provider: Set(c.provider.clone()),
            base_url: Set(c.base_url.clone()),
            api_key: Set(c.api_key.clone()),
            model: Set(c.model.clone()),
            updated_at: Set(now),
            embed_model: Set(String::new()),
        };
        use llm_config::Column as C;
        let upsert = OnConflict::column(C::Id)
            .update_columns([C::Provider, C::BaseUrl, C::ApiKey, C::Model, C::UpdatedAt])
            .to_owned();
        llm_config::Entity::insert(row)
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
    use crate::testing::test_db;
    use bennovel_core::modules::llm::LlmService;
    use bennovel_core::testing::FakeLlmClient;

    fn config(key: &str) -> LlmConfig {
        LlmConfig {
            provider: "openai".into(),
            base_url: "https://api.openai.com/v1/".into(),
            api_key: key.into(),
            model: "m".into(),
        }
    }

    #[tokio::test]
    async fn saves_replaces_and_forgets_the_llm() {
        let repo = SeaOrmLlmConfigRepo::new(test_db().await);
        assert!(repo.load().await.unwrap().is_none());
        repo.save(Some(&config("a")), 1).await.unwrap();
        repo.save(Some(&config("b")), 2).await.unwrap();
        assert_eq!(repo.load().await.unwrap().unwrap().api_key, "b");
        repo.save(None, 3).await.unwrap();
        assert!(repo.load().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn the_service_keeps_the_saved_key_through_the_adapter() {
        let s = LlmService::new(
            SeaOrmLlmConfigRepo::new(test_db().await),
            FakeLlmClient::default(),
        );
        s.set(Some(config("sk-1"))).await.unwrap();
        s.set(Some(config(""))).await.unwrap();
        let saved = s.settings().await.unwrap().unwrap();
        assert_eq!(
            (saved.has_key, saved.base_url.as_str()),
            (true, "https://api.openai.com/v1")
        );
    }
}
