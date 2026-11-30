use super::OpenAiChat;
use bennovel_core::ai_kit::{AiError, Chat};
use bennovel_core::modules::llm::{LlmClient, LlmConfig};
use std::sync::Arc;

/// `LlmClient` for any chat API in the OpenAI format.
pub struct OpenAiClient;

impl LlmClient for OpenAiClient {
    fn check(&self, config: &LlmConfig) -> Result<(), AiError> {
        let api = OpenAiChat::new(config.clone());
        api.post(&serde_json::json!({
            "model": config.model,
            "messages": [{ "role": "user", "content": "Reply with OK." }],
            "max_tokens": 5,
        }))?;
        Ok(())
    }

    fn open(&self, config: LlmConfig) -> Arc<dyn Chat> {
        Arc::new(OpenAiChat::new(config))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::serve_http;

    #[test]
    fn opens_a_chat_named_after_its_model() {
        let c = LlmConfig {
            provider: "custom".into(),
            base_url: "http://localhost:1/v1".into(),
            api_key: String::new(),
            model: "m-1".into(),
        };
        assert_eq!(OpenAiClient.open(c).model(), "m-1");
    }

    #[test]
    fn a_refused_key_is_an_auth_error() {
        let (url, server) = serve_http(
            "401 Unauthorized",
            "application/json",
            r#"{"error":{"message":"Incorrect API key"}}"#,
        );
        match OpenAiClient.check(&LlmConfig {
            provider: "custom".into(),
            base_url: url,
            api_key: "sk".into(),
            model: "m".into(),
        }) {
            Err(AiError::Auth(m)) => assert_eq!(m, "Incorrect API key"),
            other => panic!("{other:?}"),
        }
        server.join().unwrap();
    }
}
