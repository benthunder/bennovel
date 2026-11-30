//! Smart merge with AI: one block of entries asked about, the groups read back.

use super::prompts::merge_prompt;
use crate::ai_kit::steps::{AgentStep, FnStep};
use crate::ai_kit::{Agent, Chat, Flow, FlowCtx, Prompt, StepOutcome};
use crate::modules::wiki::{MergeAnswer, MergeRecords, WikiEntry};
use crate::shared::AppError;
use std::sync::Arc;

/// Reads `list` (the records, one per line) and `uids` (the block in order); leaves
/// the groups in `answers`. With `one`, only the group of entry [1].
pub fn merge_flow(llm: Arc<dyn Chat>, one: bool, book: &str) -> Flow {
    Flow {
        name: "smart_merge",
        steps: vec![
            Box::new(AgentStep::new(
                "reply",
                Agent {
                    prompt: Prompt::new("smart_merge", merge_prompt(one, book), "{{list}}"),
                    tools: vec![],
                    llm,
                    max_turns: 1,
                },
            )),
            Box::new(FnStep::new("answers", move |ctx| {
                let uids: Vec<String> = ctx
                    .get("uids")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let uids: Vec<&str> = uids.iter().map(String::as_str).collect();
                let answers = MergeAnswer::read(ctx.str("reply")?, &uids, one);
                let answers =
                    serde_json::to_value(answers).map_err(|e| AppError::Other(e.to_string()))?;
                ctx.set("answers", answers);
                Ok(StepOutcome::Done)
            })),
        ],
    }
}

/// Asks the AI about one block of entries, numbered from 1 in order.
pub async fn ask_block(
    llm: Arc<dyn Chat>,
    rec: &MergeRecords,
    block: &[&WikiEntry],
    one: bool,
) -> Result<Vec<MergeAnswer>, AppError> {
    if block.is_empty() {
        return Ok(vec![]);
    }
    let list: Vec<String> = block
        .iter()
        .enumerate()
        .map(|(i, e)| rec.line(i + 1, e))
        .collect();
    let uids: Vec<&str> = block.iter().map(|e| e.uid.as_str()).collect();
    let mut ctx = FlowCtx::new()
        .with("list", list.join("\n"))
        .with("uids", uids);
    merge_flow(llm, one, &rec.book).run(&mut ctx).await?;
    Ok(ctx
        .get("answers")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{wiki_entry, FakeChat};
    use serde_json::json;

    #[tokio::test]
    async fn a_block_is_sent_as_numbered_records_and_read_back_by_uid() {
        let all = vec![
            wiki_entry("a", "character", "Seol-Hwi", "Seol-Hwi"),
            wiki_entry("b", "character", "Seol Hwi", "Tuyết Hui"),
        ];
        let rec = MergeRecords::new(all, &[], &[], "ko");
        let llm = Arc::new(FakeChat::new(vec![json!(
            r#"{"groups":[{"ids":[1,2],"keep":2,"name":"Tuyết Huy","why":"cùng một người"}]}"#
        )]));
        let block: Vec<&WikiEntry> = rec.all.iter().collect();
        let got = ask_block(llm.clone(), &rec, &block, true).await.unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].uids, vec!["a", "b"]);
        assert_eq!(got[0].keep.as_deref(), Some("b"));
        let sent = &llm.calls()[0];
        assert!(sent[0]["content"]
            .as_str()
            .unwrap()
            .contains("Chỉ trả về nhóm có mục số [1]"));
        let user = sent[1]["content"].as_str().unwrap();
        assert!(
            user.starts_with("[1] Seol-Hwi | gốc: Seol-Hwi\n[2] Tuyết Hui"),
            "{user}"
        );
    }

    #[tokio::test]
    async fn an_empty_block_asks_nothing() {
        let rec = MergeRecords::new(vec![], &[], &[], "ko");
        let llm = Arc::new(FakeChat::new(vec![]));
        assert!(ask_block(llm.clone(), &rec, &[], false)
            .await
            .unwrap()
            .is_empty());
        assert!(llm.calls().is_empty());
    }

    #[tokio::test]
    async fn the_llm_error_is_kept() {
        let rec = MergeRecords::new(vec![wiki_entry("a", "place", "Hua", "Hoa")], &[], &[], "ko");
        let block: Vec<&WikiEntry> = rec.all.iter().collect();
        let err = ask_block(Arc::new(FakeChat::new(vec![])), &rec, &block, false)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Ai(crate::ai_kit::AiError::Empty)));
    }
}
