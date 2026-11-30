use super::AiError;

/// LLM port: one system prompt and one user message in, the reply out. Adapters
/// (`library::llm::OpenAi`) implement it; tests use `testing::FakeChat`.
pub trait Chat: Send + Sync {
    fn chat(&self, system: &str, user: &str) -> Result<String, AiError>;
    /// The model name kept with each translation.
    fn model(&self) -> &str;
    /// One turn with tools (OpenAI `tools` format): the assistant message as the API
    /// gives it, with `tool_calls` when the model wants a tool run.
    fn chat_tools(
        &self,
        _messages: &[serde_json::Value],
        _tools: &serde_json::Value,
    ) -> Result<serde_json::Value, AiError> {
        Err(AiError::Other("tools-unsupported".into()))
    }
    /// `chat_tools` with a `tool_choice` ("auto", "required", or one function) and the
    /// temperature of a translation. A reply cut at the length limit is `Truncated`.
    fn chat_tools_with(
        &self,
        messages: &[serde_json::Value],
        tools: &serde_json::Value,
        _choice: &serde_json::Value,
    ) -> Result<serde_json::Value, AiError> {
        self.chat_tools(messages, tools)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::testing::FakeChat;
    use serde_json::json;

    #[test]
    fn chat_tools_with_falls_back_to_chat_tools() {
        let llm = FakeChat::new(vec![json!("hi")]);
        let reply = llm
            .chat_tools_with(&[], &json!([]), &json!("auto"))
            .unwrap();
        assert_eq!(reply["content"], "hi");
    }
}
