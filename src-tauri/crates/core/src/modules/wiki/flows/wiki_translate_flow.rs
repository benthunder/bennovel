//! Translating a book's wiki: one batch of entries or relations per request.

use super::prompts::wiki_translate_prompt;
use crate::ai_kit::steps::AgentStep;
use crate::ai_kit::{Agent, AiError, BoxFuture, Chat, Flow, FlowCtx, Prompt};
use crate::modules::wiki::translate_batches::Item;
use crate::modules::wiki::{TranslateSection, WikiTranslated};
use crate::shared::{parse_object, AppError};
use serde_json::{json, Value};
use std::sync::Arc;

/// Reads `request` (the batch as JSON); leaves the model's reply in `reply`.
pub fn wiki_translate_flow(llm: Arc<dyn Chat>, lang: &str) -> Flow {
    Flow {
        name: "translate_wiki",
        steps: vec![Box::new(AgentStep::new(
            "reply",
            Agent {
                prompt: Prompt::new("translate_wiki", wiki_translate_prompt(lang), "{{request}}"),
                tools: vec![],
                llm,
                max_turns: 1,
            },
        ))],
    }
}

/// Asks for one batch in `lang` (a language's name); the answer's ids are those of
/// `items`. A reply that can't be read, or a request or reply too long for the model,
/// is asked again in two halves, so a long batch keeps what can be had. Returns what
/// was translated and the first failure, if any.
pub fn ask_batch<'a>(
    llm: Arc<dyn Chat>,
    lang: &'a str,
    section: TranslateSection,
    items: &'a [Item],
) -> BoxFuture<'a, (WikiTranslated, Option<AiError>)> {
    Box::pin(async move {
        let error = match reply(llm.clone(), lang, section, items).await {
            Ok(text) => match parse_object::<WikiTranslated>(&text) {
                Some(t) => return (with_ids(t, items), None),
                None => AiError::Other(format!(
                    "unreadable reply: {}",
                    text.chars().take(200).collect::<String>()
                )),
            },
            Err(e) => e,
        };
        if items.len() < 2 || !too_big(&error) {
            return (WikiTranslated::default(), Some(error));
        }
        let (a, b) = items.split_at(items.len() / 2);
        let (mut first, e1) = ask_batch(llm.clone(), lang, section, a).await;
        let (second, e2) = ask_batch(llm, lang, section, b).await;
        first.entries.extend(second.entries);
        first.relations.extend(second.relations);
        (first, e1.or(e2))
    })
}

/// The model's reply to one batch; a reply cut at the length limit is kept as it is.
async fn reply(
    llm: Arc<dyn Chat>,
    lang: &str,
    section: TranslateSection,
    items: &[Item],
) -> Result<String, AiError> {
    let list: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(i, (_, v))| {
            let mut v = v.clone();
            v["id"] = json!(i);
            v
        })
        .collect();
    let request = json!({ section.key(): list }).to_string();
    let mut ctx = FlowCtx::new().with("request", request);
    match wiki_translate_flow(llm, lang).run(&mut ctx).await {
        Ok(()) => Ok(ctx.str("reply").map(str::to_string).unwrap_or_default()),
        Err(AppError::Ai(AiError::Truncated(text))) => Ok(text),
        Err(AppError::Ai(e)) => Err(e),
        Err(e) => Err(AiError::Other(e.to_string())),
    }
}

/// The answer with ids put back to the items' own; unknown ids are dropped.
fn with_ids(mut t: WikiTranslated, items: &[Item]) -> WikiTranslated {
    let id = |i: usize| items.get(i).map(|(id, _)| *id);
    t.entries
        .retain_mut(|e| id(e.id).map(|n| e.id = n).is_some());
    t.relations
        .retain_mut(|r| id(r.id).map(|n| r.id = n).is_some());
    t
}

/// Whether a failed request may go through in smaller pieces: a reply cut short or
/// unreadable, a slow answer, or the API saying the request is too long.
fn too_big(e: &AiError) -> bool {
    match e {
        AiError::Other(_) | AiError::Empty | AiError::Timeout => true,
        AiError::Http(413, _) => true,
        AiError::Http(400 | 422, msg) => {
            let m = msg.to_ascii_lowercase();
            [
                "token",
                "context",
                "too long",
                "length",
                "maximum",
                "too large",
            ]
            .iter()
            .any(|w| m.contains(w))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeChat, FnChat};

    fn items(n: usize) -> Vec<Item> {
        (0..n)
            .map(|i| (i + 10, json!({ "original_name": format!("n{i}") })))
            .collect()
    }

    #[tokio::test]
    async fn the_answer_takes_the_items_own_ids() {
        let llm = Arc::new(FakeChat::new(vec![json!(
            r#"{"entries":[{"id":"1","name":"B"},{"id":7,"name":"X"}]}"#
        )]));
        let (t, e) = ask_batch(llm.clone(), "English", TranslateSection::Entries, &items(2)).await;
        assert!(e.is_none());
        assert_eq!(t.entries.len(), 1);
        assert_eq!((t.entries[0].id, t.entries[0].name.as_str()), (11, "B"));
        let sent = llm.calls()[0].to_string();
        assert!(sent.contains("into English") && sent.contains("original_name"));
    }

    #[tokio::test]
    async fn a_batch_the_model_cannot_take_whole_is_asked_in_halves() {
        let llm = Arc::new(FnChat::new(|_, user| {
            let v: Value = serde_json::from_str(user).unwrap();
            let list = v["entries"].as_array().unwrap();
            if list.len() > 2 {
                return Err(AiError::Truncated(r#"{"entries":[{"id":0,"na"#.into()));
            }
            let out: Vec<Value> = list
                .iter()
                .map(|e| json!({ "id": e["id"], "name": "ok" }))
                .collect();
            Ok(json!({ "entries": out }).to_string())
        }));
        let (t, e) = ask_batch(llm.clone(), "English", TranslateSection::Entries, &items(4)).await;
        assert!(e.is_none());
        let mut ids: Vec<usize> = t.entries.iter().map(|e| e.id).collect();
        ids.sort();
        assert_eq!(ids, vec![10, 11, 12, 13]);
        assert_eq!(llm.calls().len(), 3);
    }

    #[tokio::test]
    async fn a_refused_key_is_not_split() {
        let llm = Arc::new(FnChat::new(|_, _| Err(AiError::Auth("no".into()))));
        let (t, e) = ask_batch(
            llm.clone(),
            "English",
            TranslateSection::Relations,
            &items(4),
        )
        .await;
        assert!(matches!(e, Some(AiError::Auth(_))) && t.relations.is_empty());
        assert_eq!(llm.calls().len(), 1);
    }
}
