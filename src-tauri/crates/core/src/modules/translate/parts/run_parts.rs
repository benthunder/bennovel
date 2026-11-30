use super::{answer_part, Ask, PartStore, PartTools};
use crate::ai_kit::{AiError, Chat};
use crate::modules::translate::flows::prompts::context_prompt;
use crate::modules::translate::reply_text::{
    clean, context_of, fit, fnv1a, reply_paragraphs, split_reply, IMAGE_MARK,
};
use crate::shared::AppError;
use futures::channel::mpsc;
use futures::StreamExt;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Text sent to the LLM in one go, in characters.
pub const CHUNK_CHARS: usize = 3500;

/// A chapter back from the LLM: its paragraphs, the title's reply, the wiki facts.
pub type Parts = (Vec<String>, Option<String>, Vec<String>);

/// The system prompt for a part's text.
pub type SystemPrompt = Arc<dyn Fn(&str) -> String + Send + Sync>;
/// Called with (parts done, parts in all).
pub type Progress = Arc<dyn Fn(usize, usize) + Send + Sync>;

/// How `run_parts` asks: each part's system prompt, and what goes with the parts.
#[derive(Clone)]
pub struct PartRun {
    pub system: SystemPrompt,
    /// Added to a part asked as text, so its reply also brings the wiki facts.
    pub extract: String,
    pub tools: Option<Arc<PartTools>>,
    /// A system prompt and the title, asked alongside the parts.
    pub title: Option<(String, String)>,
    pub progress: Option<Progress>,
    pub stop: Option<Arc<AtomicBool>>,
    /// Parts sent to the LLM at the same time (at least one).
    pub parallel: usize,
}

impl PartRun {
    /// Parts asked as text with `system`, one at a time.
    pub fn new(system: SystemPrompt) -> Self {
        Self {
            system,
            extract: String::new(),
            tools: None,
            title: None,
            progress: None,
            stop: None,
            parallel: 1,
        }
    }

    /// The reply to one request, on a worker thread.
    fn answer(&self, llm: &dyn Chat, ask: &Ask) -> Result<String, AiError> {
        match ask {
            Ask::Part { paras, context, .. } => {
                let system = &self.system;
                let prompt = |text: &str| match context {
                    Some(c) => format!("{}{}", system(text), context_prompt(c)),
                    None => system(text),
                };
                let paras: Vec<&str> = paras.iter().map(String::as_str).collect();
                answer_part(llm, &prompt, &self.extract, &paras, self.tools.as_deref())
            }
            Ask::Title(prompt, text) => AiError::keep_cut(llm.chat(prompt, text)),
        }
    }

    fn stopped(&self) -> bool {
        self.stop.as_ref().is_some_and(|s| s.load(Ordering::SeqCst))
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
pub async fn run_parts<S: PartStore>(
    llm: Arc<dyn Chat>,
    paragraphs: &[String],
    run: &PartRun,
    store: Option<&S>,
) -> Result<Parts, AppError> {
    // Whole blocks are gathered up to about `CHUNK_CHARS`: a part is the blocks
    // `start..start + len` of the chapter, and a picture ends the part before it.
    let mut pieces: Vec<(usize, Vec<String>)> = Vec::new();
    let mut chunk: Vec<String> = Vec::new();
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
            chunk.push(p.clone());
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
        before = paras.last().map(String::as_str);
    }
    let parts = asks.len();
    if let Some((prompt, text)) = &run.title {
        asks.push(Ask::Title(prompt.clone(), text.clone()));
    }
    let total = asks.len();
    // A part's key in the cache; the title's is told apart from the text parts'.
    let key = |i: usize, text: &str| {
        let kind = if i < parts { "p" } else { "t" };
        format!("{kind}:{:016x}:{}", fnv1a(text), text.len())
    };
    let mut replies: Vec<Option<String>> = vec![None; total];
    // The parts kept from an earlier try.
    if let Some(c) = store {
        for (i, ask) in asks.iter().enumerate() {
            if let Some(reply) = c.get(&key(i, &ask.text())).await? {
                if let Some((start, blocks)) = ask.blocks(&reply) {
                    c.place(start, &blocks).await?;
                }
                replies[i] = Some(reply);
            }
        }
    }
    let mut done = replies.iter().filter(|r| r.is_some()).count();
    if let Some(p) = &run.progress {
        p(done, total);
    }

    // why: `Chat` blocks, so the asks run on threads of their own and the replies
    // come back here, where the store is written without blocking a runtime.
    let asks = Arc::new(asks);
    let todo: VecDeque<usize> = (0..total).filter(|&i| replies[i].is_none()).collect();
    let workers = run.parallel.max(1).min(todo.len());
    let todo = Arc::new(Mutex::new(todo));
    let failed = Arc::new(AtomicBool::new(false));
    let (tx, mut rx) = mpsc::unbounded::<(usize, Result<String, AiError>)>();
    for _ in 0..workers {
        let (llm, run, asks, todo, failed, tx) = (
            llm.clone(),
            run.clone(),
            asks.clone(),
            todo.clone(),
            failed.clone(),
            tx.clone(),
        );
        std::thread::spawn(move || loop {
            if failed.load(Ordering::SeqCst) {
                return;
            }
            let Some(i) = todo.lock().unwrap().pop_front() else {
                return;
            };
            let reply = if run.stopped() {
                Err(AiError::Stopped)
            } else {
                run.answer(llm.as_ref(), &asks[i])
            };
            let failed_now = reply.is_err();
            if failed_now {
                failed.store(true, Ordering::SeqCst);
            }
            if tx.unbounded_send((i, reply)).is_err() || failed_now {
                return;
            }
        });
    }
    drop(tx);
    let mut first_error: Option<AiError> = None;
    while let Some((i, reply)) = rx.next().await {
        let reply = match reply {
            Ok(reply) => reply,
            Err(e) => {
                first_error.get_or_insert(e);
                continue;
            }
        };
        if let Some(c) = store {
            // Not kept is only slower next time: the part is asked again.
            if let Err(e) = c.put(&key(i, &asks[i].text()), &reply).await {
                eprintln!("ai part cache: {e}");
            }
            // The part's blocks go in the translation where they belong.
            if let Some((start, blocks)) = asks[i].blocks(&reply) {
                if let Err(e) = c.place(start, &blocks).await {
                    eprintln!("ai draft: {e}");
                }
            }
        }
        replies[i] = Some(reply);
        done += 1;
        if let Some(p) = &run.progress {
            p(done, total);
        }
    }
    if let Some(e) = first_error {
        return Err(e.into());
    }
    let mut replies = replies.into_iter().map(Option::unwrap_or_default);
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
    use crate::modules::translate::reply_text::{split_paragraphs, CONTEXT_CHARS, WIKI_MARK};
    use crate::testing::{FakeChat, FakePartStore, FnChat};
    use serde_json::json;

    fn echo() -> Arc<FnChat> {
        Arc::new(FnChat::new(|_, user| Ok(format!("[{user}]"))))
    }

    fn system() -> SystemPrompt {
        Arc::new(|_: &str| "sys".to_string())
    }

    /// Each paragraph of a request back as "[tr] …".
    fn tr(user: &str) -> String {
        let out: Vec<String> = split_paragraphs(user)
            .iter()
            .map(|p| format!("[tr] {p}"))
            .collect();
        out.join("\n\n")
    }

    fn translator() -> Arc<FnChat> {
        Arc::new(FnChat::new(|_, user| Ok(tr(user))))
    }

    /// `n` paragraphs "p<i> " followed by `len` times `fill`.
    fn long(n: usize, fill: &str, len: usize) -> Vec<String> {
        (0..n)
            .map(|i| format!("p{i} {}", fill.repeat(len)))
            .collect()
    }

    async fn run_text(
        llm: Arc<dyn Chat>,
        paragraphs: &[String],
        run: PartRun,
    ) -> Result<Parts, AppError> {
        run_parts(llm, paragraphs, &run, None::<&()>).await
    }

    /// A run through the tools; the lookup answers `found`.
    fn with_tools(found: &'static str) -> (PartRun, Arc<PartTools>) {
        let tools = Arc::new(PartTools::new(
            "",
            Arc::new(move |_: &str| found.to_string()),
            Arc::new(|_| {}),
        ));
        let run = PartRun {
            extract: "EXTRACT".into(),
            tools: Some(tools.clone()),
            ..PartRun::new(system())
        };
        (run, tools)
    }

    fn calls(list: &[(&str, serde_json::Value)]) -> serde_json::Value {
        FakeChat::tool_calls(list)
    }

    #[tokio::test]
    async fn parts_come_back_in_place_around_pictures_with_the_title() {
        let paragraphs: Vec<String> = ["a", "\u{FFFC}img", "b"].map(String::from).to_vec();
        let run = PartRun {
            title: Some(("title".into(), "T".into())),
            parallel: 3,
            ..PartRun::new(system())
        };
        let (out, title, found) = run_parts(echo(), &paragraphs, &run, None::<&()>)
            .await
            .unwrap();
        assert_eq!(out, vec!["[a]", "\u{FFFC}img", "[b]"]);
        assert_eq!((title.as_deref(), found.len()), (Some("[T]"), 0));
    }

    #[tokio::test]
    async fn kept_replies_are_not_asked_again_and_each_part_is_placed() {
        let paragraphs: Vec<String> = vec!["x".repeat(CHUNK_CHARS), "y".into()];
        let store = FakePartStore::default();
        let run = PartRun::new(system());
        let llm = echo();
        run_parts(llm.clone(), &paragraphs, &run, Some(&store))
            .await
            .unwrap();
        assert_eq!(llm.calls().len(), 2);
        assert_eq!(store.placed().len(), 2);
        let again = echo();
        let (out, _, _) = run_parts(again.clone(), &paragraphs, &run, Some(&store))
            .await
            .unwrap();
        assert_eq!((again.calls().len(), out[1].as_str()), (0, "[y]"));
    }

    #[tokio::test]
    async fn a_stop_ends_the_run() {
        let paragraphs = vec!["a".to_string()];
        let run = PartRun {
            stop: Some(Arc::new(AtomicBool::new(true))),
            ..PartRun::new(system())
        };
        let err = run_parts(echo(), &paragraphs, &run, None::<&()>)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Ai(AiError::Stopped)));
    }

    #[tokio::test]
    async fn the_first_error_is_returned() {
        let llm = Arc::new(FnChat::new(|_, _| Err(AiError::Other("down".into()))));
        let run = PartRun::new(system());
        let err = run_parts(llm, &["a".to_string()], &run, None::<&()>)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Ai(AiError::Other(m)) if m == "down"));
    }

    #[tokio::test]
    async fn as_many_parts_as_the_setting_go_to_the_llm_at_once() {
        let paragraphs = long(8, "word ", CHUNK_CHARS / 5);
        for want in [1, 2, 5] {
            let llm = Arc::new(FnChat::new(|_, user| Ok(tr(user))).slow(30));
            let run = PartRun {
                parallel: want,
                ..PartRun::new(system())
            };
            let (out, _, _) = run_text(llm.clone(), &paragraphs, run).await.unwrap();
            assert_eq!((out.len(), llm.most_at_once()), (paragraphs.len(), want));
        }
    }

    #[tokio::test]
    async fn long_chapters_go_in_parts_at_once_and_come_back_in_order() {
        let mut paragraphs = long(12, "x", 1200);
        paragraphs.extend(["\u{FFFC}pic".to_string(), "last".to_string()]);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let run = PartRun {
            title: Some(("title".into(), "Chapter 1".into())),
            progress: Some(Arc::new(move |done, total| {
                log.lock().unwrap().push((done, total))
            })),
            parallel: 3,
            ..PartRun::new(system())
        };
        let llm = translator();
        let (out, title, _) = run_text(llm.clone(), &paragraphs, run).await.unwrap();
        let want: Vec<String> = paragraphs
            .iter()
            .map(|p| match p.starts_with(IMAGE_MARK) {
                true => p.clone(),
                false => format!("[tr] {p}"),
            })
            .collect();
        assert_eq!(out, want);
        assert_eq!(title.as_deref(), Some("[tr] Chapter 1"));
        // 12 long paragraphs make 6 parts, the last line a 7th, plus the title.
        assert_eq!(llm.calls().len(), 8);
        assert_eq!(seen.lock().unwrap().last(), Some(&(8, 8)));
    }

    #[tokio::test]
    async fn each_part_gets_the_end_of_the_part_before() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let llm = Arc::new(FnChat::new(move |system, user| {
            log.lock()
                .unwrap()
                .push((system.to_string(), user.to_string()));
            Ok(tr(user))
        }));
        let paragraphs = long(4, "x", 1500);
        run_text(llm, &paragraphs, PartRun::new(system()))
            .await
            .unwrap();
        let calls = seen.lock().unwrap();
        assert_eq!(calls.len(), 2);
        let (first, second) = (&calls[0], &calls[1]);
        assert!(first.1.starts_with("p0") && !first.0.contains("<<<"));
        // The second part sees the end of p1, not p1 itself in full.
        let context = format!("<<<\n{}\n>>>", "x".repeat(CONTEXT_CHARS));
        assert!(second.0.contains(&context) && !second.1.contains("p1"));
    }

    /// Cuts every reply off when it was asked for more than `max` characters.
    fn short(max: usize) -> Arc<FnChat> {
        Arc::new(FnChat::new(move |_, user| {
            let reply = format!("{}\n{WIKI_MARK}\n{{}}", tr(user));
            match user.chars().count() > max {
                true => Err(AiError::Truncated(reply.chars().take(max / 2).collect())),
                false => Ok(reply),
            }
        }))
    }

    #[tokio::test]
    async fn a_cut_off_part_comes_back_whole_with_the_facts_of_each_piece() {
        let paragraphs = long(6, "y", 500);
        let llm = short(1200);
        let (out, _, found) = run_text(llm.clone(), &paragraphs, PartRun::new(system()))
            .await
            .unwrap();
        let want: Vec<String> = paragraphs.iter().map(|p| format!("[tr] {p}")).collect();
        assert_eq!(out, want);
        assert!(llm.calls().len() > 1);
        assert_eq!(found.len(), 1);
        assert!(found[0].matches("{}").count() >= 2);
    }

    #[tokio::test]
    async fn a_long_paragraph_cut_off_is_split_between_sentences() {
        let long = format!("{}. ", "z".repeat(99))
            .repeat(10)
            .trim()
            .to_string();
        let (out, _, _) = run_text(
            short(600),
            std::slice::from_ref(&long),
            PartRun::new(system()),
        )
        .await
        .unwrap();
        assert_eq!(out.len(), 1, "still one paragraph: {out:?}");
        assert_eq!(out[0].replace("[tr] ", ""), long);
        // Too short to cut: the error stands.
        let err = run_text(
            short(10),
            &["a b c d e f g h i j k l".into()],
            PartRun::new(system()),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, AppError::Ai(AiError::Truncated(_))));
    }

    #[tokio::test]
    async fn a_part_comes_back_through_the_tools_in_one_request() {
        let paragraphs = ["Trần Bình An đối với Tề tiên sinh nói.", "Hắn đi."].map(String::from);
        let facts = json!({ "entries": [{ "name": "Tề tiên sinh", "kind": "character" }] });
        let text = json!({ "paragraphs": ["Trần Bình An nói với Tề tiên sinh.", "Hắn rời đi."] });
        let llm = Arc::new(FakeChat::new(vec![calls(&[
            ("process_content", text),
            ("process_wiki", facts.clone()),
        ])]));
        let (run, _) = with_tools("[]");
        let (out, _, found) = run_text(llm.clone(), &paragraphs, run).await.unwrap();
        assert_eq!(
            out,
            vec!["Trần Bình An nói với Tề tiên sinh.", "Hắn rời đi."]
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].trim(), facts.to_string());
        // One tool request; the prompt says how to answer, not the JSON way.
        assert_eq!((llm.calls().len(), llm.tools().len()), (1, 1));
        let system = llm.calls()[0][0]["content"].as_str().unwrap().to_string();
        assert!(system.starts_with("sys") && system.contains("process_content"));
        assert!(!system.contains("EXTRACT"));
    }

    #[tokio::test]
    async fn a_reply_in_words_or_bad_arguments_fall_back_to_text() {
        let paragraphs = ["Một.", "Hai."].map(String::from);
        // A reply in words instead of the tool is the text, as a text answer is.
        let llm = Arc::new(FakeChat::new(vec![
            json!({ "role": "assistant", "content": "Một!\n\nHai!" }),
        ]));
        let (out, _, _) = run_text(llm, &paragraphs, with_tools("[]").0)
            .await
            .unwrap();
        assert_eq!(out, vec!["Một!", "Hai!"]);
        // Arguments that are not JSON: asked again as text.
        let bad = json!({ "role": "assistant", "content": null, "tool_calls": [
            { "id": "x", "function": { "name": "process_content", "arguments": "{\"paragraphs\": [\"cut" } }
        ] });
        let llm = Arc::new(FakeChat::new(vec![bad, json!("[txt] Một.\n\n[txt] Hai.")]));
        let (out, _, _) = run_text(llm.clone(), &paragraphs, with_tools("[]").0)
            .await
            .unwrap();
        assert_eq!(out, vec!["[txt] Một.", "[txt] Hai."]);
        assert_eq!(llm.calls().len() - llm.tools().len(), 1);
    }
}
