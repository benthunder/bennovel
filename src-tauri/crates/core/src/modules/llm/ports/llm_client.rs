use super::super::LlmConfig;
use crate::ai_kit::{AiError, Chat};
use std::sync::Arc;

/// Outbound port: the chat API an `LlmConfig` points at. Blocking (HTTP).
pub trait LlmClient: Send + Sync {
    /// Checks the API answers with these settings (a tiny request).
    fn check(&self, config: &LlmConfig) -> Result<(), AiError>;

    /// The chat API for these settings.
    fn open(&self, config: LlmConfig) -> Arc<dyn Chat>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeLlmClient;

    fn assert_port<T: LlmClient>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeLlmClient::default());
    }
}
