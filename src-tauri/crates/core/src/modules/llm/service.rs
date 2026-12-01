use super::{normalize_base, LlmClient, LlmConfig, LlmConfigRepo, LlmSettings};
use crate::ai_kit::{AiError, Chat};
use crate::shared::{now_ms, AppError};
use std::sync::Arc;

/// The library's LLM: its settings, saving them once the API answers, and the chat.
pub struct LlmService<R: LlmConfigRepo, C: LlmClient> {
    repo: R,
    client: C,
}

impl<R: LlmConfigRepo, C: LlmClient> LlmService<R, C> {
    pub fn new(repo: R, client: C) -> Self {
        Self { repo, client }
    }

    /// The saved LLM without its key.
    pub async fn settings(&self) -> Result<Option<LlmSettings>, AppError> {
        Ok(self.repo.load().await?.map(LlmSettings::from))
    }

    /// The saved LLM's chat API; `llm-not-set` without one.
    pub async fn chat(&self) -> Result<Arc<dyn Chat>, AppError> {
        let config = self.repo.load().await?.ok_or(AiError::NotSet)?;
        Ok(self.client.open(config))
    }

    /// Saves the LLM after checking it answers (an empty key keeps the saved one for
    /// the same provider and address); None forgets it. Blocks on the check.
    pub async fn set(&self, config: Option<LlmConfig>) -> Result<(), AppError> {
        let Some(config) = config else {
            return self.repo.save(None, now_ms()).await;
        };
        let config = self.with_saved_key(config).await?;
        if config.base_url.is_empty() || config.model.trim().is_empty() {
            return Err(AiError::Other("base URL and model are needed".into()).into());
        }
        self.client.check(&config)?;
        self.repo.save(Some(&trimmed(config)), now_ms()).await
    }

    /// `config` with the saved key when its key is left empty, as long as it is for
    /// the same provider and address (a key is never sent to another server).
    async fn with_saved_key(&self, mut config: LlmConfig) -> Result<LlmConfig, AppError> {
        config.base_url = normalize_base(&config.base_url);
        if !config.api_key.trim().is_empty() {
            return Ok(config);
        }
        if let Some(saved) = self.repo.load().await? {
            if saved.provider == config.provider.trim() && saved.base_url == config.base_url {
                config.api_key = saved.api_key;
            }
        }
        Ok(config)
    }
}

/// The settings as they are saved: trimmed, the address normalized.
fn trimmed(c: LlmConfig) -> LlmConfig {
    LlmConfig {
        provider: c.provider.trim().into(),
        base_url: normalize_base(&c.base_url),
        api_key: c.api_key.trim().into(),
        model: c.model.trim().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeLlmClient, FakeLlmConfigRepo};

    fn config(provider: &str, base: &str, key: &str) -> LlmConfig {
        LlmConfig {
            provider: provider.into(),
            base_url: base.into(),
            api_key: key.into(),
            model: " m ".into(),
        }
    }

    fn service() -> LlmService<FakeLlmConfigRepo, FakeLlmClient> {
        LlmService::new(FakeLlmConfigRepo::default(), FakeLlmClient::default())
    }

    #[tokio::test]
    async fn a_saved_key_stays_with_its_server() {
        let s = service();
        let first = config("openai", "https://api.openai.com/v1", "sk-1");
        s.set(Some(first)).await.unwrap();
        let same = config("openai", "https://api.openai.com/v1/", "");
        s.set(Some(same)).await.unwrap();
        assert_eq!(s.repo.load().await.unwrap().unwrap().api_key, "sk-1");
        let other = config("custom", "http://localhost:11434/v1", "");
        s.set(Some(other)).await.unwrap();
        let saved = s.repo.load().await.unwrap().unwrap();
        assert_eq!((saved.api_key.as_str(), saved.model.as_str()), ("", "m"));
    }

    #[tokio::test]
    async fn an_llm_is_saved_only_once_it_answers() {
        let s = LlmService::new(FakeLlmConfigRepo::default(), FakeLlmClient::refusing());
        let err = s.set(Some(config("openai", "u", "sk"))).await.unwrap_err();
        assert!(matches!(err, AppError::Ai(AiError::Auth(_))));
        assert!(s.settings().await.unwrap().is_none());
        let err = service()
            .set(Some(config("openai", "", "sk")))
            .await
            .unwrap_err();
        assert!(err.to_string().ends_with("base URL and model are needed"));
    }

    #[tokio::test]
    async fn its_chat_comes_from_the_saved_settings_and_none_forgets_it() {
        let s = service();
        assert!(matches!(
            s.chat().await.err(),
            Some(AppError::Ai(AiError::NotSet))
        ));
        s.set(Some(config("openai", "u", "sk"))).await.unwrap();
        assert_eq!(s.chat().await.unwrap().model(), "m");
        assert!(s.settings().await.unwrap().unwrap().has_key);
        s.set(None).await.unwrap();
        assert!(s.settings().await.unwrap().is_none());
    }
}
