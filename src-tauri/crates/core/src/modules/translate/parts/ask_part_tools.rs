use super::PartTools;
use crate::ai_kit::{AiError, Chat};
use crate::modules::translate::reply_text::{paragraph_blocks, WIKI_MARK};
use crate::modules::wiki::flows::learn_prompts::{PART_FACTS, PART_LOOKUP, PART_TEXT};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Lookups a part may make before it must hand in its text.
const MAX_LOOKUPS: usize = 3;

/// A part asked through `tools`: the text from `process_content`, then `WIKI_MARK` and
/// the facts from `process_wiki` (the reply a text answer gives, so the cache and the
/// wiki read both alike). `lookup_wiki` is answered and the part asked again, up to
/// `MAX_LOOKUPS` times. None when the part has to be asked as text instead: the model
/// answered without the text tool, its arguments were not JSON, or the reply was cut
/// off (the text way splits the part). A refusal of tools turns them off for the rest.
pub fn ask_part_tools(
    llm: &dyn Chat,
    prompt: &dyn Fn(&str) -> String,
    paras: &[&str],
    tools: &PartTools,
) -> Result<Option<String>, AiError> {
    let text = paras.join("\n\n");
    let mut messages = vec![
        json!({ "role": "system", "content": format!("{}{}", prompt(&text), tools.note) }),
        json!({ "role": "user", "content": text }),
    ];
    let mut facts: Vec<String> = Vec::new();
    for round in 0..=MAX_LOOKUPS {
        let choice = if round < MAX_LOOKUPS {
            json!("auto")
        } else {
            json!({ "type": "function", "function": { "name": PART_TEXT } })
        };
        let msg = match llm.chat_tools_with(&messages, &tools.defs, &choice) {
            Ok(m) => m,
            Err(AiError::Truncated(_)) => return Ok(None),
            Err(e) if e.refuses_tools() => {
                tools.off.store(true, Ordering::SeqCst);
                return Ok(None);
            }
            Err(e) => return Err(e),
        };
        let calls: Vec<Value> = msg
            .get("tool_calls")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if calls.is_empty() {
            // Answered in words: that is the text, as a text answer would be.
            let content = msg.get("content").and_then(Value::as_str).unwrap_or("");
            return Ok((!content.trim().is_empty()).then(|| content.to_string()));
        }
        let mut written: Option<String> = None;
        let mut answers: Vec<Value> = Vec::new();
        for call in &calls {
            let id = call.get("id").and_then(Value::as_str).unwrap_or("");
            let f = call.get("function");
            let name = f
                .and_then(|f| f.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let args: Option<Value> = f
                .and_then(|f| f.get("arguments"))
                .and_then(Value::as_str)
                .and_then(|a| serde_json::from_str(a).ok());
            let answer = match name {
                n if n == PART_TEXT => {
                    let Some(blocks) = args
                        .as_ref()
                        .and_then(|a| a.get("paragraphs"))
                        .and_then(paragraph_blocks)
                    else {
                        return Ok(None);
                    };
                    written = Some(blocks.join("\n\n"));
                    "ok".to_string()
                }
                n if n == PART_FACTS => {
                    if let Some(a) = args.filter(Value::is_object) {
                        // Into the wiki now: the parts sent after this one find it.
                        (tools.keep)(&a.to_string());
                        facts.push(a.to_string());
                    }
                    "ok".to_string()
                }
                n if n == PART_LOOKUP => {
                    let q = args
                        .as_ref()
                        .and_then(|a| a.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    (tools.lookup)(q)
                }
                _ => "unknown tool".to_string(),
            };
            answers.push(json!({ "role": "tool", "tool_call_id": id, "content": answer }));
        }
        if let Some(written) = written {
            let mut reply = written;
            if !facts.is_empty() {
                reply.push_str(&format!("\n{WIKI_MARK}\n{}", facts.join("\n")));
            }
            return Ok(Some(reply));
        }
        // Looked up (or only recorded facts): answer every call and ask again.
        messages.push(msg);
        messages.extend(answers);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeChat;
    use std::sync::{Arc, Mutex};

    #[test]
    fn looks_a_name_up_keeps_the_facts_and_hands_in_the_text() {
        let llm = FakeChat::new(vec![
            FakeChat::tool_call(PART_LOOKUP, json!({ "name": "Lin" })),
            FakeChat::tool_calls(&[
                (PART_FACTS, json!({ "entries": [] })),
                (PART_TEXT, json!({ "paragraphs": ["Một.", "Hai."] })),
            ]),
        ]);
        let kept = Arc::new(Mutex::new(Vec::new()));
        let into = kept.clone();
        let tools = PartTools::new(
            "",
            Arc::new(|q| format!("found {q}")),
            Arc::new(move |f| into.lock().unwrap().push(f.to_string())),
        );
        let reply = ask_part_tools(&llm, &|_| "sys".into(), &["a", "b"], &tools)
            .unwrap()
            .unwrap();
        assert_eq!(
            reply,
            format!("Một.\n\nHai.\n{WIKI_MARK}\n{{\"entries\":[]}}")
        );
        assert_eq!(kept.lock().unwrap().len(), 1);
        assert_eq!(llm.calls()[1][3]["content"], "found Lin");
    }

    #[test]
    fn a_refusal_turns_the_tools_off() {
        let tools = PartTools::new("", Arc::new(|_| String::new()), Arc::new(|_| {}));
        let refusing = crate::testing::FnChat::new(|_, _| Ok(String::new()));
        assert_eq!(
            ask_part_tools(&refusing, &|_| String::new(), &["a"], &tools).unwrap(),
            None
        );
        assert!(tools.off.load(Ordering::SeqCst));
    }
}
