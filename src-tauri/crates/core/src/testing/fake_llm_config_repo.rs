use crate::modules::llm::{LlmConfig, LlmConfigRepo};
use crate::shared::AppError;
use std::sync::Mutex;

/// In-memory `LlmConfigRepo`.
#[derive(Default)]
pub struct FakeLlmConfigRepo {
    saved: Mutex<Option<LlmConfig>>,
}

impl LlmConfigRepo for FakeLlmConfigRepo {
    async fn load(&self) -> Result<Option<LlmConfig>, AppError> {
        Ok(self.saved.lock().unwrap().clone())
    }

    async fn save(&self, config: Option<&LlmConfig>, _now: i64) -> Result<(), AppError> {
        *self.saved.lock().unwrap() = config.cloned();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn keeps_the_last_saved() {
        let repo = FakeLlmConfigRepo::default();
        let c = LlmConfig {
            provider: "p".into(),
            base_url: "u".into(),
            api_key: String::new(),
            model: "m".into(),
        };
        repo.save(Some(&c), 1).await.unwrap();
        assert_eq!(repo.load().await.unwrap(), Some(c));
    }
}
