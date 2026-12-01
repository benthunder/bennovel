use super::{AiError, Chat, FlowCtx, Prompt, Tool};
use crate::shared::AppError;
use serde_json::{json, Value};
use std::sync::Arc;

/// How an agent's error ends when the model never answered in text.
const OUT_OF_TURNS: &str = "ran out of turns";

/// An LLM with a prompt and tools; loops tool calls until the model answers in text.
pub struct Agent {
    pub prompt: Prompt,
    pub tools: Vec<Arc<dyn Tool>>,
    pub llm: Arc<dyn Chat>,
    pub max_turns: u8,
}

impl Agent {
    /// Whether `e` is an agent that used all its turns calling tools, for callers that
    /// keep what the tools did.
    pub fn ran_out(e: &AppError) -> bool {
        matches!(e, AppError::Ai(AiError::Other(m)) if m.ends_with(OUT_OF_TURNS))
    }

    /// The model's final text reply.
    pub async fn run(&self, ctx: &mut FlowCtx) -> Result<String, AppError> {
        let (system, user) = self.prompt.render(&ctx.vars)?;
        if self.tools.is_empty() {
            return Ok(self.llm.chat(&system, &user)?);
        }
        let schemas = self.schemas();
        let mut messages = vec![
            json!({ "role": "system", "content": system }),
            json!({ "role": "user", "content": user }),
        ];
        for _ in 0..self.max_turns.max(1) {
            let msg = self.llm.chat_tools(&messages, &schemas)?;
            let calls = msg
                .get("tool_calls")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if calls.is_empty() {
                let text = msg
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                return Ok(text.to_string());
            }
            messages.push(json!({
                "role": "assistant",
                "content": msg.get("content").cloned().unwrap_or(Value::Null),
                "tool_calls": calls,
            }));
            for call in &calls {
                let answer = self.call(call, ctx).await?;
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": call.get("id").cloned().unwrap_or(Value::Null),
                    "content": answer.to_string(),
                }));
            }
        }
        Err(AiError::Other(format!("agent `{}` {OUT_OF_TURNS}", self.prompt.name)).into())
    }

    fn schemas(&self) -> Value {
        self.tools
            .iter()
            .map(|t| {
                let mut function = t.schema();
                function["name"] = t.name().into();
                json!({ "type": "function", "function": function })
            })
            .collect()
    }

    async fn call(&self, call: &Value, ctx: &mut FlowCtx) -> Result<Value, AppError> {
        let function = &call["function"];
        let name = function["name"].as_str().unwrap_or_default();
        let args = function["arguments"]
            .as_str()
            .and_then(|a| serde_json::from_str(a).ok())
            .unwrap_or_else(|| json!({}));
        match self.tools.iter().find(|t| t.name() == name) {
            Some(tool) => tool.run(args, ctx).await,
            // why: tell the model instead of failing, so it can correct itself.
            None => Ok(json!({ "error": format!("unknown tool `{name}`") })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeChat, FakeTool};

    fn agent(llm: Arc<FakeChat>, tools: Vec<Arc<dyn Tool>>, max_turns: u8) -> Agent {
        Agent {
            prompt: Prompt::new("ask", "You answer in {{lang}}.", "{{question}}"),
            tools,
            llm,
            max_turns,
        }
    }

    fn ctx() -> FlowCtx {
        FlowCtx::new().with("lang", "vi").with("question", "Who?")
    }

    #[tokio::test]
    async fn without_tools_sends_the_rendered_prompt() {
        let llm = Arc::new(FakeChat::new(vec![json!("Lâm")]));
        let reply = agent(llm.clone(), vec![], 1).run(&mut ctx()).await.unwrap();
        assert_eq!(reply, "Lâm");
        let sent = &llm.calls()[0];
        assert_eq!(sent[0]["content"], "You answer in vi.");
        assert_eq!(sent[1]["content"], "Who?");
    }

    #[tokio::test]
    async fn runs_tool_calls_then_returns_the_text_reply() {
        let llm = Arc::new(FakeChat::new(vec![
            FakeChat::tool_call("lookup_term", json!({ "term": "Lin" })),
            json!("Lâm"),
        ]));
        let tool = Arc::new(FakeTool::new("lookup_term", json!({ "vi": "Lâm" })));
        let reply = agent(llm.clone(), vec![tool.clone()], 3)
            .run(&mut ctx())
            .await
            .unwrap();
        assert_eq!(reply, "Lâm");
        assert_eq!(tool.calls(), vec![json!({ "term": "Lin" })]);
        let second = &llm.calls()[1];
        assert_eq!(second[3]["role"], "tool");
        assert_eq!(second[3]["content"], json!({ "vi": "Lâm" }).to_string());
    }

    #[tokio::test]
    async fn sends_tool_schemas_with_their_names() {
        let llm = Arc::new(FakeChat::new(vec![json!("ok")]));
        let tool = Arc::new(FakeTool::new("lookup_term", json!(null)));
        agent(llm.clone(), vec![tool], 1)
            .run(&mut ctx())
            .await
            .unwrap();
        assert_eq!(llm.tools()[0][0]["function"]["name"], "lookup_term");
    }

    #[tokio::test]
    async fn an_unknown_tool_is_reported_back_to_the_model() {
        let llm = Arc::new(FakeChat::new(vec![
            FakeChat::tool_call("nope", json!({})),
            json!("done"),
        ]));
        let tool = Arc::new(FakeTool::new("lookup_term", json!(null)));
        agent(llm.clone(), vec![tool], 2)
            .run(&mut ctx())
            .await
            .unwrap();
        assert!(llm.calls()[1][3]["content"]
            .as_str()
            .unwrap()
            .contains("unknown tool"));
    }

    #[tokio::test]
    async fn stops_after_max_turns() {
        let llm = Arc::new(FakeChat::new(vec![
            FakeChat::tool_call("lookup_term", json!({})),
            FakeChat::tool_call("lookup_term", json!({})),
        ]));
        let tool = Arc::new(FakeTool::new("lookup_term", json!(null)));
        let err = agent(llm, vec![tool], 2).run(&mut ctx()).await.unwrap_err();
        assert!(Agent::ran_out(&err));
        assert!(!Agent::ran_out(&AppError::Invalid("x".into())));
    }
}
