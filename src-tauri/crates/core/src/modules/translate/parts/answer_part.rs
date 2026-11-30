use super::{ask_part, ask_part_tools, PartTools};
use crate::ai_kit::{AiError, Chat};
use crate::modules::translate::reply_text::{chatter, split_reply, CHATTER_ERROR, NO_CHATTER};
use std::sync::atomic::Ordering;

/// A part's reply: through `tools` when given and on, else as text with `extract`
/// added to its prompt. A reply that talks to the user (asks back, comments) instead
/// of giving the text is asked once more as text with the rule in front, then fails.
/// The facts of a text answer go in the wiki through `tools.keep` as soon as it is in;
/// those that came through the tools are there already.
pub fn answer_part(
    llm: &dyn Chat,
    prompt: &dyn Fn(&str) -> String,
    extract: &str,
    paras: &[&str],
    tools: Option<&PartTools>,
) -> Result<String, AiError> {
    let by_tools = match tools {
        Some(t) if !t.off.load(Ordering::SeqCst) => ask_part_tools(llm, prompt, paras, t)?,
        _ => None,
    };
    let with_extract = |text: &str| format!("{}{extract}", prompt(text));
    let (mut reply, mut kept) = match by_tools {
        Some(reply) => (reply, true),
        None => (ask_part(llm, &with_extract, paras)?, false),
    };
    if chatter(split_reply(&reply).0, paras) {
        let firm = |text: &str| format!("{}{NO_CHATTER}", with_extract(text));
        reply = ask_part(llm, &firm, paras)?;
        kept = false;
        if chatter(split_reply(&reply).0, paras) {
            return Err(AiError::Other(CHATTER_ERROR.into()));
        }
    }
    if let (false, Some(t), (_, Some(facts))) = (kept, tools, split_reply(&reply)) {
        (t.keep)(facts);
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::translate::reply_text::WIKI_MARK;
    use crate::testing::FnChat;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_text_answer_keeps_its_facts_and_chatter_is_asked_again() {
        let asked = Mutex::new(0);
        let llm = FnChat::new(move |system, _| {
            let mut n = asked.lock().unwrap();
            *n += 1;
            match (*n, system.contains(NO_CHATTER)) {
                (1, false) => Ok("Could you provide the text?".into()),
                _ => Ok(format!("Một.\n{WIKI_MARK}\n{{\"entries\":[]}}")),
            }
        });
        let kept = Arc::new(Mutex::new(Vec::new()));
        let into = kept.clone();
        let tools = PartTools::new(
            "",
            Arc::new(|_| String::new()),
            Arc::new(move |f| into.lock().unwrap().push(f.trim().to_string())),
        );
        let reply = answer_part(&llm, &|_| "sys".into(), "", &["Một."], Some(&tools)).unwrap();
        assert!(reply.starts_with("Một."));
        assert_eq!(kept.lock().unwrap().as_slice(), ["{\"entries\":[]}"]);
        assert!(tools.off.load(Ordering::SeqCst));
    }

    #[test]
    fn chatter_twice_fails() {
        let llm = FnChat::new(|_, _| Ok("Could you provide the text?".into()));
        let err = answer_part(&llm, &|_| String::new(), "", &["Một."], None).unwrap_err();
        assert_eq!(
            err.to_string(),
            AiError::Other(CHATTER_ERROR.into()).to_string()
        );
    }
}
