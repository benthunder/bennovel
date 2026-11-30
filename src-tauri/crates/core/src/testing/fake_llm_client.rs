use crate::ai_kit::{AiError, Chat};
use crate::modules::llm::{LlmClient, LlmConfig};
use crate::testing::FnChat;
use std::sync::Arc;

/// `LlmClient` with no network: every API answers (or, `refusing`, turns the key
/// down); its chat echoes the user text, named after the model.
#[derive(Default)]
pub struct FakeLlmClient {
    refuse: bool,
}

impl FakeLlmClient {
    pub fn refusing() -> Self {
        Self { refuse: true }
    }
}

impl LlmClient for FakeLlmClient {
    fn check(&self, _config: &LlmConfig) -> Result<(), AiError> {
        match self.refuse {
            true => Err(AiError::Auth("refused".into())),
            false => Ok(()),
        }
    }

    fn open(&self, config: LlmConfig) -> Arc<dyn Chat> {
        Arc::new(FnChat::new(|_, user| Ok(user.to_string())).named(&config.model))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusing_client_turns_every_key_down() {
        let c = LlmConfig {
            provider: "p".into(),
            base_url: "u".into(),
            api_key: "k".into(),
            model: "m".into(),
        };
        assert!(FakeLlmClient::default().check(&c).is_ok());
        assert!(FakeLlmClient::refusing().check(&c).is_err());
        assert_eq!(FakeLlmClient::default().open(c).model(), "m");
    }
}
