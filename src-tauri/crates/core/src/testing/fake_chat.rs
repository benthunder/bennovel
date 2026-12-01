use crate::ai_kit::{AiError, Chat};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Scripted LLM: each call takes the next reply (a string, or an assistant message
/// object) and records what was sent. No replies left is `AiError::Empty`.
pub struct FakeChat {
    replies: Mutex<VecDeque<Value>>,
    calls: Mutex<Vec<Value>>,
    tools: Mutex<Vec<Value>>,
    /// Every call fails as if the server could not be reached.
    down: bool,
}

impl FakeChat {
    pub fn new(replies: Vec<Value>) -> Self {
        Self {
            replies: Mutex::new(replies.into()),
            calls: Mutex::new(Vec::new()),
            tools: Mutex::new(Vec::new()),
            down: false,
        }
    }

    /// An LLM that can't be reached: every call is `AiError::Network`.
    pub fn unreachable() -> Self {
        Self {
            down: true,
            ..Self::new(vec![])
        }
    }

    /// An assistant message calling one tool.
    pub fn tool_call(name: &str, args: Value) -> Value {
        Self::tool_calls(&[(name, args)])
    }

    /// An assistant message calling several tools at once.
    pub fn tool_calls(calls: &[(&str, Value)]) -> Value {
        let calls: Vec<Value> = calls
            .iter()
            .enumerate()
            .map(|(i, (name, args))| {
                let id = match i {
                    0 => format!("call_{name}"),
                    _ => format!("call_{name}_{i}"),
                };
                json!({
                    "id": id,
                    "type": "function",
                    "function": { "name": name, "arguments": args.to_string() },
                })
            })
            .collect();
        json!({ "role": "assistant", "content": null, "tool_calls": calls })
    }

    /// The messages of each call, in order.
    pub fn calls(&self) -> Vec<Value> {
        self.calls.lock().unwrap().clone()
    }

    /// The tool schemas of each tool call, in order.
    pub fn tools(&self) -> Vec<Value> {
        self.tools.lock().unwrap().clone()
    }

    fn next(&self) -> Result<Value, AiError> {
        if self.down {
            return Err(AiError::Network("unreachable".into()));
        }
        self.replies
            .lock()
            .unwrap()
            .pop_front()
            .ok_or(AiError::Empty)
    }
}

impl Chat for FakeChat {
    fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
        self.calls.lock().unwrap().push(json!([
            { "role": "system", "content": system },
            { "role": "user", "content": user },
        ]));
        match self.next()? {
            Value::String(s) => Ok(s),
            other => Ok(other["content"].as_str().unwrap_or_default().to_string()),
        }
    }

    fn model(&self) -> &str {
        "fake"
    }

    fn chat_tools(&self, messages: &[Value], tools: &Value) -> Result<Value, AiError> {
        self.calls
            .lock()
            .unwrap()
            .push(Value::from(messages.to_vec()));
        self.tools.lock().unwrap().push(tools.clone());
        Ok(match self.next()? {
            Value::String(s) => json!({ "role": "assistant", "content": s }),
            other => other,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_in_order_then_runs_out() {
        let llm = FakeChat::new(vec![json!("a"), json!("b")]);
        assert_eq!(llm.chat("s", "u").unwrap(), "a");
        assert_eq!(llm.chat("s", "u").unwrap(), "b");
        assert!(matches!(llm.chat("s", "u"), Err(AiError::Empty)));
        assert_eq!(llm.calls().len(), 3);
    }

    #[test]
    fn tool_call_builds_an_openai_assistant_message() {
        let msg = FakeChat::tool_call("lookup_term", json!({ "term": "x" }));
        let function = &msg["tool_calls"][0]["function"];
        assert_eq!(function["name"], "lookup_term");
        assert_eq!(function["arguments"], "{\"term\":\"x\"}");
    }

    #[test]
    fn an_unreachable_llm_fails_every_call() {
        let llm = FakeChat::unreachable();
        assert!(matches!(llm.chat("s", "u"), Err(AiError::Network(_))));
        assert_eq!(llm.calls().len(), 1);
    }
}
