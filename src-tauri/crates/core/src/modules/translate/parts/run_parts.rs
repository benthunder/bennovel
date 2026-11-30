use super::{answer_part, Ask, PartStore, PartTools};
use crate::ai_kit::{AiError, Chat};
use crate::modules::translate::flows::prompts::context_prompt;
use crate::modules::translate::reply_text::{
    clean, context_of, fit, fnv1a, reply_paragraphs, split_reply, IMAGE_MARK,
};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

/// Text sent to the LLM in one go, in characters.
pub const CHUNK_CHARS: usize = 3500;

/// A chapter back from the LLM: its paragraphs, the title's reply, the wiki facts.
pub type Parts = (Vec<String>, Option<String>, Vec<String>);

/// How `run_parts` asks: each part's system prompt, and what goes with the parts.
pub struct PartRun<'a> {
    /// The system prompt for a part's text.
    pub system: &'a (dyn Fn(&str) -> String + Sync),
    /// Added to a part asked as text, so its reply also brings the wiki facts.
    pub extract: &'a str,
    pub tools: Option<&'a PartTools<'a>>,
    /// A system prompt and the title, asked alongside the parts.
    pub title: Option<(String, String)>,
    /// Called with (parts done, parts in all).
    pub progress: Option<&'a (dyn Fn(usize, usize) + Send + Sync)>,
    pub store: Option<&'a dyn PartStore>,
    pub stop: Option<&'a AtomicBool>,
    /// Parts sent to the LLM at the same time (at least one).
    pub parallel: usize,
}

impl<'a> PartRun<'a> {
    /// Parts asked as text with `system`, one at a time, nothing kept.
    pub fn new(system: &'a (dyn Fn(&str) -> String + Sync)) -> Self {
        Self {
            system,
            extract: "",
            tools: None,
            title: None,
            progress: None,
            store: None,
            stop: None,
            parallel: 1,
        }
    }
}

/// Sends the text paragraphs in parts of about `CHUNK_CHARS`, `run.parallel` at a
/// time, each with the system prompt `run.system` makes for it (through the tools
/// first, when given), and puts the replies back in order; pictures stay where they
/// are. The title is asked alongside the parts. Whatever a part's reply has after
/// `WIKI_MARK` comes back on its own, one per part. The first error stops what has
/// not started yet and is returned; so does `stop` (as `AiError::Stopped`). Replies
/// found in the store are not asked again, and each new one goes in it.
///
/// Where two parts meet the text must read on as one, so each part after the first
/// is sent with the end of the part before it (as context, not to translate); a
/// reply cut off by the model's length limit is asked again in two halves instead
/// of losing its end; and a reply that put its paragraphs on single lines is split
/// on those lines, so the parts do not run into each other.
pub fn run_parts(llm: &dyn Chat, paragraphs: &[String], run: &PartRun) -> Result<Parts, AiError> {
    let system = run.system;
    // Whole blocks are gathered up to about `CHUNK_CHARS`: a part is the blocks
    // `start..start + len` of the chapter, and a picture ends the part before it.
    let mut pieces: Vec<(usize, Vec<&str>)> = Vec::new();
    let mut chunk: Vec<&str> = Vec::new();
    let mut size = 0;
    for (i, p) in paragraphs.iter().enumerate() {
        let picture = p.starts_with(IMAGE_MARK);
        let len = p.chars().count();
        if !chunk.is_empty() && (picture || size + len > CHUNK_CHARS) {
            pieces.push((i - chunk.len(), std::mem::take(&mut chunk)));
            size = 0;
        }
        if !picture {
            size += len;
            chunk.push(p);
        }
    }
    if !chunk.is_empty() {
        pieces.push((paragraphs.len() - chunk.len(), chunk));
    }

    // The requests: each text part with the end of the one before it, then the title.
    let mut before: Option<&str> = None;
    let mut asks: Vec<Ask> = Vec::new();
    for (start, paras) in &pieces {
        asks.push(Ask::Part {
            start: *start,
            paras: paras.clone(),
            context: before.map(context_of),
        });
        before = paras.last().copied();
    }
    let parts = asks.len();
    if let Some((prompt, text)) = &run.title {
        asks.push(Ask::Title(prompt, text));
    }
    let total = asks.len();
    let replies: Vec<Mutex<Option<String>>> = (0..total).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let failed: Mutex<Option<AiError>> = Mutex::new(None);
    // A part's key in the cache; the title's is told apart from the text parts'.
    let key = |i: usize, text: &str| {
        let kind = if i < parts { "p" } else { "t" };
        format!("{kind}:{:016x}:{}", fnv1a(text), text.len())
    };
    // The parts kept from an earlier try.
    let mut kept = 0;
    if let Some(c) = run.store {
        for (i, ask) in asks.iter().enumerate() {
            if let Some(reply) = c.get(&key(i, &ask.text()))? {
                if let Some((start, blocks)) = ask.blocks(&reply) {
                    c.place(start, &blocks)?;
                }
                *replies[i].lock().unwrap() = Some(reply);
                kept += 1;
            }
        }
    }
    done.store(kept, Ordering::SeqCst);
    if let Some(p) = run.progress {
        p(kept, total);
    }
    std::thread::scope(|s| {
        for _ in 0..run.parallel.max(1).min(total) {
            s.spawn(|| loop {
                if failed.lock().unwrap().is_some() {
                    return;
                }
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(ask) = asks.get(i) else {
                    return;
                };
                if replies[i].lock().unwrap().is_some() {
                    continue;
                }
                if run.stop.is_some_and(|s| s.load(Ordering::SeqCst)) {
                    failed.lock().unwrap().get_or_insert(AiError::Stopped);
                    return;
                }
                let reply = match ask {
                    Ask::Part { paras, context, .. } => {
                        let prompt = |text: &str| match context {
                            Some(c) => format!("{}{}", system(text), context_prompt(c)),
                            None => system(text),
                        };
                        answer_part(llm, &prompt, run.extract, paras, run.tools)
                    }
                    Ask::Title(prompt, text) => AiError::keep_cut(llm.chat(prompt, text)),
                };
                match reply {
                    Ok(reply) => {
                        if let Some(c) = run.store {
                            // Not kept is only slower next time: the part is asked again.
                            if let Err(e) = c.put(&key(i, &ask.text()), &reply) {
                                eprintln!("ai part cache: {e}");
                            }
                            // The part's blocks go in the translation where they belong.
                            if let Some((start, blocks)) = ask.blocks(&reply) {
                                if let Err(e) = c.place(start, &blocks) {
                                    eprintln!("ai draft: {e}");
                                }
                            }
                        }
                        *replies[i].lock().unwrap() = Some(reply);
                        let n = done.fetch_add(1, Ordering::SeqCst) + 1;
                        if let Some(p) = run.progress {
                            p(n, total);
                        }
                    }
                    Err(e) => {
                        failed.lock().unwrap().get_or_insert(e);
                        return;
                    }
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    let mut replies = replies
        .into_iter()
        .map(|r| r.into_inner().unwrap().unwrap_or_default());
    // Put back by place: pictures stay where they are, each part's blocks go where
    // the blocks it was made from are.
    let mut out: Vec<String> = paragraphs
        .iter()
        .map(|p| {
            if p.starts_with(IMAGE_MARK) {
                p.clone()
            } else {
                String::new()
            }
        })
        .collect();
    let mut found = Vec::new();
    for (start, paras) in &pieces {
        let reply = replies.next().unwrap_or_default();
        let (text, facts) = split_reply(&reply);
        if let Some(facts) = facts {
            found.push(facts.to_string());
        }
        for (k, block) in fit(reply_paragraphs(&clean(text), paras.len()), paras.len())
            .into_iter()
            .enumerate()
        {
            out[start + k] = block;
        }
    }
    let title = (total > parts).then(|| replies.next().unwrap_or_default());
    Ok((out, title, found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FnChat;
    use std::collections::HashMap;

    /// A store in memory: replies by key and the draft by position.
    #[derive(Default)]
    struct Kept {
        replies: Mutex<HashMap<String, String>>,
        draft: Mutex<Vec<(usize, Vec<String>)>>,
    }

    impl PartStore for Kept {
        fn get(&self, key: &str) -> Result<Option<String>, AiError> {
            Ok(self.replies.lock().unwrap().get(key).cloned())
        }
        fn put(&self, key: &str, reply: &str) -> Result<(), AiError> {
            self.replies
                .lock()
                .unwrap()
                .insert(key.into(), reply.into());
            Ok(())
        }
        fn place(&self, start: usize, blocks: &[String]) -> Result<(), AiError> {
            self.draft.lock().unwrap().push((start, blocks.to_vec()));
            Ok(())
        }
    }

    fn echo() -> FnChat {
        FnChat::new(|_, user| Ok(format!("[{user}]")))
    }

    #[test]
    fn parts_come_back_in_place_around_pictures_with_the_title() {
        let paragraphs: Vec<String> = ["a", "\u{FFFC}img", "b"].map(String::from).to_vec();
        let system = |_: &str| "sys".to_string();
        let run = PartRun {
            title: Some(("title".into(), "T".into())),
            parallel: 3,
            ..PartRun::new(&system)
        };
        let (out, title, found) = run_parts(&echo(), &paragraphs, &run).unwrap();
        assert_eq!(out, vec!["[a]", "\u{FFFC}img", "[b]"]);
        assert_eq!((title.as_deref(), found.len()), (Some("[T]"), 0));
    }

    #[test]
    fn kept_replies_are_not_asked_again_and_each_part_is_placed() {
        let paragraphs: Vec<String> = vec!["x".repeat(CHUNK_CHARS), "y".into()];
        let system = |_: &str| String::new();
        let store = Kept::default();
        let run = PartRun {
            store: Some(&store),
            ..PartRun::new(&system)
        };
        let llm = echo();
        run_parts(&llm, &paragraphs, &run).unwrap();
        assert_eq!(llm.calls().len(), 2);
        assert_eq!(store.draft.lock().unwrap().len(), 2);
        let again = echo();
        let (out, _, _) = run_parts(&again, &paragraphs, &run).unwrap();
        assert_eq!((again.calls().len(), out[1].as_str()), (0, "[y]"));
    }

    #[test]
    fn a_stop_ends_the_run() {
        let paragraphs = vec!["a".to_string()];
        let system = |_: &str| String::new();
        let stop = AtomicBool::new(true);
        let run = PartRun {
            stop: Some(&stop),
            ..PartRun::new(&system)
        };
        let err = run_parts(&echo(), &paragraphs, &run).unwrap_err();
        assert!(matches!(err, AiError::Stopped));
    }
}
