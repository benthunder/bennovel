//! Translating one name again: the request in, the AI's `{raw, name, kind, why}` out.

use super::prompts::retranslate_prompt;
use crate::ai_kit::steps::{AgentStep, FnStep};
use crate::ai_kit::{Agent, Chat, Flow, FlowCtx, Prompt, StepOutcome};
use crate::shared::AppError;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// What the AI gives for a name; empty fields when it answered something else.
#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct NameAnswer {
    pub raw: String,
    pub name: String,
    pub kind: String,
    pub why: String,
}

/// Reads `request`; leaves the parsed answer in `answer`.
pub fn retranslate_flow(llm: Arc<dyn Chat>, book: &str) -> Flow {
    Flow {
        name: "retranslate_name",
        steps: vec![
            Box::new(AgentStep::new(
                "reply",
                Agent {
                    // why: the system text is rendered here, so its JSON braces are plain text.
                    prompt: Prompt::new("retranslate", retranslate_prompt(book), "{{request}}"),
                    tools: vec![],
                    llm,
                    max_turns: 1,
                },
            )),
            Box::new(FnStep::new("answer", |ctx| {
                let answer = read_answer(ctx.str("reply")?);
                let answer =
                    serde_json::to_value(answer).map_err(|e| AppError::Other(e.to_string()))?;
                ctx.set("answer", answer);
                Ok(StepOutcome::Done)
            })),
        ],
    }
}

fn read_answer(reply: &str) -> NameAnswer {
    match (reply.find('{'), reply.rfind('}')) {
        (Some(a), Some(b)) if a < b => serde_json::from_str(&reply[a..=b]).unwrap_or_default(),
        _ => NameAnswer::default(),
    }
}

/// Asks the AI for a name once; nothing is changed.
pub async fn ask_name(
    llm: Arc<dyn Chat>,
    book: &str,
    request: &str,
) -> Result<NameAnswer, AppError> {
    let mut ctx = FlowCtx::new().with("request", request);
    retranslate_flow(llm, book).run(&mut ctx).await?;
    Ok(ctx
        .get("answer")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeChat;
    use serde_json::json;

    #[tokio::test]
    async fn reads_the_json_in_the_reply() {
        let llm = Arc::new(FakeChat::new(vec![json!(
            "Đây: {\"raw\":\"Seol-Hwi\",\"name\":\"Tuyết Huy\",\"kind\":\"character\",\"why\":\"Hán-Việt.\"}"
        )]));
        let a = ask_name(llm.clone(), "English", "Name as translated now: Tuyết Hui")
            .await
            .unwrap();
        assert_eq!((a.raw.as_str(), a.name.as_str()), ("Seol-Hwi", "Tuyết Huy"));
        let sent = llm.calls()[0].to_string();
        assert!(sent.contains("Tuyết Hui") && sent.contains("English web novels"));
    }

    #[tokio::test]
    async fn another_reply_is_an_empty_answer() {
        let llm = Arc::new(FakeChat::new(vec![json!("không biết")]));
        assert_eq!(
            ask_name(llm, "English", "x").await.unwrap(),
            NameAnswer::default()
        );
    }
}
