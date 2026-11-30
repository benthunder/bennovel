//! Ordering a book's levels with AI: every level in one request, ladders read back.

use super::prompts::LEVELS_PROMPT;
use crate::ai_kit::steps::{AgentStep, FnStep};
use crate::ai_kit::{Agent, AiError, Chat, Flow, FlowCtx, Prompt, StepOutcome};
use crate::modules::wiki::{Ladder, WikiEntry, WIKI_LANG};
use crate::shared::AppError;
use serde::Deserialize;
use std::sync::Arc;

/// A description is cut to this many letters.
const SUMMARY: usize = 120;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Reply {
    ladders: Vec<ReplyLadder>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ReplyLadder {
    system: String,
    ids: Vec<usize>,
}

/// Reads `list` (one level per line) and `uids` (the levels in order); leaves the
/// ladders in `ladders`. Each level is in one ladder at most, as the AI first placed it.
pub fn levels_flow(llm: Arc<dyn Chat>) -> Flow {
    Flow {
        name: "order_levels",
        steps: vec![
            Box::new(AgentStep::new(
                "reply",
                Agent {
                    prompt: Prompt::new("order_levels", LEVELS_PROMPT, "{{list}}"),
                    tools: vec![],
                    llm,
                    max_turns: 1,
                },
            )),
            Box::new(FnStep::new("ladders", |ctx| {
                let uids: Vec<String> = ctx
                    .get("uids")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let ladders = read_ladders(ctx.str("reply")?, &uids);
                let ladders =
                    serde_json::to_value(ladders).map_err(|e| AppError::Other(e.to_string()))?;
                ctx.set("ladders", ladders);
                Ok(StepOutcome::Done)
            })),
        ],
    }
}

fn read_ladders(reply: &str, uids: &[String]) -> Vec<Ladder> {
    let answer: Reply = match (reply.find('{'), reply.rfind('}')) {
        (Some(a), Some(b)) if a < b => serde_json::from_str(&reply[a..=b]).unwrap_or_default(),
        _ => Reply::default(),
    };
    let mut seen = vec![false; uids.len()];
    let mut out = Vec::new();
    for l in answer.ladders {
        let picked: Vec<String> = l
            .ids
            .into_iter()
            .filter(|i| *i >= 1 && *i <= uids.len())
            .filter(|i| !std::mem::replace(&mut seen[i - 1], true))
            .map(|i| uids[i - 1].clone())
            .collect();
        if !picked.is_empty() {
            out.push(Ladder {
                system: l.system.trim().to_string(),
                uids: picked,
            });
        }
    }
    out
}

fn cut(s: &str, n: usize) -> String {
    match s.chars().count() <= n {
        true => s.to_string(),
        false => s.chars().take(n).collect::<String>() + "…",
    }
}

/// One level as the AI reads it, numbered `n`.
fn line(n: usize, e: &WikiEntry) -> String {
    let shown = e.names.get(WIKI_LANG).map(String::as_str).unwrap_or("");
    let mut parts = vec![format!("[{n}] {}", e.name)];
    if !shown.is_empty() && shown != e.name {
        parts.push(format!("= {shown}"));
    }
    if !e.meta.system.is_empty() {
        parts.push(format!("ladder: {}", e.meta.system));
    }
    if let Some(r) = e.rank {
        parts.push(format!("rank: {r}"));
    }
    if let Some(c) = e.first_chapter {
        parts.push(format!("first in chapter {c}"));
    }
    if let Some(s) = e
        .summaries
        .get(WIKI_LANG)
        .or_else(|| e.summaries.values().next())
    {
        parts.push(format!("— {}", cut(s, SUMMARY)));
    }
    parts.join(" | ")
}

/// Asks the AI to order `levels` into ladders; nothing is changed. An answer without
/// any ladder is `levels-no-answer`.
pub async fn ask_ladders(
    llm: Arc<dyn Chat>,
    levels: &[WikiEntry],
) -> Result<Vec<Ladder>, AppError> {
    if levels.is_empty() {
        return Ok(vec![]);
    }
    let list: Vec<String> = levels
        .iter()
        .enumerate()
        .map(|(i, e)| line(i + 1, e))
        .collect();
    let uids: Vec<&str> = levels.iter().map(|e| e.uid.as_str()).collect();
    let mut ctx = FlowCtx::new()
        .with("list", list.join("\n"))
        .with("uids", uids);
    levels_flow(llm).run(&mut ctx).await?;
    let ladders: Vec<Ladder> = ctx
        .get("ladders")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    if ladders.is_empty() {
        return Err(AiError::Other("levels-no-answer".into()).into());
    }
    Ok(ladders)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{wiki_entry, FakeChat};
    use serde_json::json;

    fn levels() -> Vec<WikiEntry> {
        let mut jin = wiki_entry("jin", "level", "Kim Đan", "Kim Đan");
        jin.rank = Some(1);
        jin.meta.system = "Tu luyện".into();
        jin.first_chapter = Some(3);
        jin.summaries.insert(WIKI_LANG.into(), "x".repeat(130));
        vec![
            jin,
            wiki_entry("lian", "level", "Lian Qi", "Luyện Khí"),
            wiki_entry("dan", "level", "Dan Shi", "Đan sư"),
        ]
    }

    #[tokio::test]
    async fn levels_are_sent_numbered_and_each_lands_in_one_ladder() {
        let llm = Arc::new(FakeChat::new(vec![json!(
            r#"{"ladders":[{"system":" Tu luyện ","ids":[2,1,2,9]},{"system":"Luyện đan","ids":[3,1]}]}"#
        )]));
        let ladders = ask_ladders(llm.clone(), &levels()).await.unwrap();
        assert_eq!(
            ladders,
            vec![
                Ladder {
                    system: "Tu luyện".into(),
                    uids: vec!["lian".into(), "jin".into()]
                },
                Ladder {
                    system: "Luyện đan".into(),
                    uids: vec!["dan".into()]
                },
            ]
        );
        let user = llm.calls()[0][1]["content"].as_str().unwrap().to_string();
        let first = user.lines().next().unwrap();
        assert!(
            first.starts_with("[1] Kim Đan | ladder: Tu luyện | rank: 1 | first in chapter 3 | — "),
            "{first}"
        );
        assert!(first.ends_with("…"));
        assert!(user.contains("[2] Lian Qi | = Luyện Khí"));
    }

    #[tokio::test]
    async fn no_ladder_in_the_answer_is_an_error_and_no_levels_ask_nothing() {
        let llm = Arc::new(FakeChat::new(vec![json!("không biết")]));
        let err = ask_ladders(llm.clone(), &levels()).await.unwrap_err();
        assert_eq!(err.to_string(), "llm-other: levels-no-answer");
        assert!(ask_ladders(llm, &[]).await.unwrap().is_empty());
    }
}
