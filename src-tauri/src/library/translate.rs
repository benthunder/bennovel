//! AI translation of an imported book's chapter with the user's own LLM (llm.rs).
//!
//! A chapter goes through the core `ChapterService` (detect → recall → translate →
//! save → learn), with the book's memory from `LegacyBookMemory`. A selected passage
//! still runs its own flow here (recall → translate → save) until it moves to core.

use super::llm::{AiError, Chat};
use crate::modules::translate::LegacyBookMemory;
use bennovel_core::ai_kit::steps::StateStep;
use bennovel_core::ai_kit::{self, FlowCtx, StepOutcome};
pub use bennovel_core::modules::translate::flows::prompts::{
    book_rules, context_prompt, translate_prompt,
};
pub use bennovel_core::modules::translate::langs::{
    check_rewrite, check_target, AUTO, LANGS, STYLES,
};
use bennovel_core::modules::translate::parts::{answer_part, PartTools};
use bennovel_core::modules::translate::reply_text::{
    clean, context_of, fit, reply_paragraphs, split_reply, IMAGE_MARK,
};
use bennovel_core::modules::translate::{
    BookMemory, ChapterVersion, MemoryAt, Prefs, SourceText, TranslationRepo,
};
pub use bennovel_core::modules::translate::{Mode, Translated};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::translate::SeaOrmTranslationRepo;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use bennovel_core::modules::translate::parts::Progress as OnProgress;
pub use bennovel_core::modules::translate::{
    ChapterHooks as Hooks, ChapterRequest as Request, OnStage, Stage,
};

/// Runs the flow for one chapter and saves the result. `conn` must be a library
/// file on disk (the save step opens it again).
#[cfg(test)]
pub fn run(conn: &Connection, llm: Arc<dyn Chat>, req: Request) -> Result<Translated, AiError> {
    run_with(conn, llm, req, Hooks::default())
}

/// `run`, reporting progress and learning the wiki as `hooks` say.
pub fn run_with(
    conn: &Connection,
    llm: Arc<dyn Chat>,
    req: Request,
    hooks: Hooks,
) -> Result<Translated, AiError> {
    let path = file_of(conn);
    Ok(crate::shared::block_on_library(path, |db| async move {
        crate::modules::translate::chapter_service(db, path)
            .run(llm, req, hooks)
            .await
    })?)
}

/// Where a flow's state is kept in its vars.
const STATE: &str = "state";

/// Runs a flow over `state` (its steps are sync work and LLM calls) and gives the state
/// back; an error comes back as the step's own `AiError`.
fn run_state<S: Serialize + serde::de::DeserializeOwned>(
    flow: ai_kit::Flow,
    state: S,
) -> Result<S, AiError> {
    let value = serde_json::to_value(state).map_err(|e| AiError::Other(e.to_string()))?;
    let mut ctx = FlowCtx::new().with(STATE, value);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| AiError::Other(e.to_string()))?;
    runtime
        .block_on(flow.run(&mut ctx))
        .map_err(AiError::from)?;
    let value = ctx.get(STATE).cloned().unwrap_or_default();
    serde_json::from_value(value).map_err(|e| AiError::Other(e.to_string()))
}

/// Runs `work` on the core translation repo of the library file `db`.
fn with_texts<T: Send, Fut: std::future::Future<Output = Result<T, AppError>>>(
    db: &std::path::Path,
    work: impl FnOnce(SeaOrmTranslationRepo) -> Fut + Send,
) -> Result<T, AiError> {
    Ok(crate::shared::block_on_library(db, |d| {
        work(SeaOrmTranslationRepo::new(d))
    })?)
}

/// The library file a connection is on.
fn file_of(conn: &Connection) -> &std::path::Path {
    std::path::Path::new(conn.path().unwrap_or_default())
}

/// The chapter's own text (the original, or a human one; never an AI result): its
/// title and blocks with their positions.
fn source_blocks(conn: &Connection, chapter_id: i64) -> Result<SourceText, AiError> {
    with_texts(file_of(conn), |r| async move { r.source(chapter_id).await })?
        .ok_or_else(|| AiError::Other("chapter has no text".into()))
}

/// `source_blocks` as one text: the raw blocks in order, a part's place in this list
/// being its position.
fn source_text(conn: &Connection, chapter_id: i64) -> Result<(String, String), AiError> {
    let source = source_blocks(conn, chapter_id)?;
    let paragraphs: Vec<String> = source.blocks.into_iter().map(|(_, p)| p).collect();
    Ok((source.title, paragraphs.join("\n\n")))
}

/// The book's source language as the app passes it on: always `AUTO`. The app does
/// not guess it (a title or author name in another script misled it); the model finds
/// it from the text in the same request that translates or rewrites.
pub fn detect(_conn: &Connection, _llm: &dyn Chat, _novel_id: i64) -> Result<String, AiError> {
    Ok(AUTO.to_string())
}

pub(crate) use bennovel_core::shared::lang_name;

/// `check_rewrite` for a chapter before it is queued (commands.rs): its own text.
pub fn check_rewrite_chapter(
    conn: &Connection,
    chapter_id: i64,
    lang: &str,
) -> Result<(), AiError> {
    let (_, content) = source_text(conn, chapter_id)?;
    check_rewrite(lang, &content)
}

/// The book's prefs and the "translation threads" setting (core settings service).
pub(crate) fn book_settings(conn: &Connection, novel_id: i64) -> Result<(Prefs, usize), AiError> {
    let path = std::path::Path::new(conn.path().unwrap_or_default());
    Ok(crate::shared::block_on_library(path, |db| async move {
        let settings = crate::modules::translate::settings_service(db);
        Ok((
            settings.prefs(novel_id).await?,
            settings.parallel().await?.value,
        ))
    })?)
}

/// The book's glossary for `lang`: (term, name to use).
fn glossary(
    conn: &Connection,
    novel_id: i64,
    lang: &str,
) -> Result<Vec<(String, String)>, AiError> {
    with_texts(file_of(conn), |r| async move {
        r.glossary(novel_id, lang).await
    })
}

/// The AI text of a chapter in `lang` and `style`, if it was made.
pub fn get(
    conn: &Connection,
    chapter_id: i64,
    lang: &str,
    style: &str,
) -> Result<Option<Translated>, AiError> {
    Ok(crate::shared::block_on_library(
        file_of(conn),
        |db| async move {
            crate::modules::translate::translation_service(db)
                .get(chapter_id, lang, style)
                .await
        },
    )?)
}

/// The id of a book's chapter at `index` (0-based reading order).
pub fn chapter_at(conn: &Connection, novel_id: i64, index: usize) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "select id from chapters where novel_id = ?1 order by number limit 1 offset ?2",
        params![novel_id, index as i64],
        |r| r.get(0),
    )
    .optional()
}

/// What the reader asked to translate right away: the paragraphs it selected, by their
/// place in the list it shows (`shown`), into `lang` and `style`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassageRequest {
    pub novel_id: i64,
    pub chapter_id: i64,
    pub lang: String,
    pub style: String,
    pub glossary: bool,
    /// Indexes in the list of paragraphs the reader shows.
    pub shown: Vec<usize>,
    /// The reader shows the AI text in `lang` and `style` (else the raw text).
    pub from_ai: bool,
}

/// A passage translated: each paragraph with the position of the raw block it
/// translates, and whether it was written into the chapter's AI text.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Passage {
    pub positions: Vec<i64>,
    pub paragraphs: Vec<String>,
    pub saved: bool,
}

/// The chapter's original blocks with their positions (the same text `source_text`
/// gives the translation, so a block's position is the place its translation goes).
fn raw_blocks(conn: &Connection, chapter_id: i64) -> Result<Vec<(i64, String)>, AiError> {
    Ok(source_blocks(conn, chapter_id)?.blocks)
}

/// Translates the whole paragraphs the reader selected, at once, with the same prompt
/// a chapter gets (the book's glossary, genre, own instructions, the wiki's names and
/// the cast they name) and the paragraph before them as context. The original is
/// always what is sent, even when the reader shows the AI text. When the chapter has
/// a published AI text in `lang` and `style`, the new paragraphs replace those at
/// their positions; otherwise nothing is written and the reader only shows them.
///
/// Like a chapter, it runs as an `ai_kit` flow (`passage_flow`):
///
/// ```text
/// START ─► recall ─► translate ─► save ─► END
/// ```
///
/// and the translate node asks with the same three tools (`process_content`,
/// `process_wiki`, `lookup_wiki`), falling back to the text way when the model takes
/// none. Rewriting is for Vietnamese only (`check_rewrite`).
pub fn passage(
    conn: &Connection,
    llm: Arc<dyn Chat>,
    req: &PassageRequest,
) -> Result<Passage, AiError> {
    check_target(&req.lang, &req.style)?;
    let raw = raw_blocks(conn, req.chapter_id)?;
    // The reader's list → positions: the AI text's rows skip the blocks it has none for.
    let shown_positions: Vec<i64> = if req.from_ai {
        super::segments::placed(conn, req.chapter_id, &req.lang, Some(&req.style))?
            .into_iter()
            .map(|(at, _)| at)
            .collect()
    } else {
        raw.iter().map(|(at, _)| *at).collect()
    };
    let mut positions: Vec<i64> = req
        .shown
        .iter()
        .filter_map(|&k| shown_positions.get(k).copied())
        .collect();
    positions.sort_unstable();
    positions.dedup();
    // Text blocks only: a picture stays as it is.
    let picked: Vec<(i64, String)> = raw
        .iter()
        .filter(|(at, p)| {
            positions.contains(at) && !p.starts_with(IMAGE_MARK) && !p.trim().is_empty()
        })
        .map(|(at, p)| (*at, p.clone()))
        .collect();
    if picked.is_empty() {
        return Err(AiError::Other("nothing to translate".into()));
    }
    let paras: Vec<String> = picked.iter().map(|(_, p)| p.clone()).collect();
    // Told from the whole chapter: a short selection says too little of its language.
    let whole: Vec<&str> = raw
        .iter()
        .filter(|(_, p)| !p.starts_with(IMAGE_MARK))
        .map(|(_, p)| p.as_str())
        .collect();
    check_rewrite(&req.lang, &whole.join("\n\n"))?;
    let before = raw
        .iter()
        .take_while(|(at, _)| *at < picked[0].0)
        .filter(|(_, p)| !p.starts_with(IMAGE_MARK) && !p.trim().is_empty())
        .last()
        .map(|(_, p)| context_of(p));

    let terms = if req.glossary {
        glossary(conn, req.novel_id, &req.lang)?
    } else {
        Vec::new()
    };
    let (
        Prefs {
            genre,
            instructions,
        },
        _,
    ) = book_settings(conn, req.novel_id)?;
    let flow = PassageFlow {
        db: conn.path().unwrap_or_default().to_string(),
        req: req.clone(),
        positions: picked.iter().map(|(at, _)| *at).collect(),
        paras,
        before,
        terms,
        genre,
        instructions,
        notes: serde_json::Value::Null,
        out: Vec::new(),
        saved: false,
    };
    let out = run_state(passage_flow(llm), flow)?;
    if out.out.is_empty() {
        return Err(AiError::Other("passage flow did not finish".into()));
    }
    Ok(Passage {
        positions: out.positions,
        paragraphs: out.out,
        saved: out.saved,
    })
}

/// The passage graph's state.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PassageFlow {
    db: String,
    req: PassageRequest,
    /// The raw blocks' positions, one per paragraph of `paras`.
    positions: Vec<i64>,
    paras: Vec<String>,
    /// The end of the paragraph before the passage, as context.
    before: Option<String>,
    terms: Vec<(String, String)>,
    genre: String,
    instructions: String,
    /// What the book's memory recalled for the passage (`BookMemory::recall`).
    notes: serde_json::Value,
    out: Vec<String>,
    saved: bool,
}

/// The passage's steps: recall → translate → save.
fn passage_flow(llm: Arc<dyn Chat>) -> ai_kit::Flow {
    let recall = |mut f: PassageFlow| -> Result<(PassageFlow, StepOutcome), AppError> {
        recall_passage(&mut f)?;
        Ok((f, StepOutcome::Next))
    };
    let translate = move |mut f: PassageFlow| -> Result<(PassageFlow, StepOutcome), AppError> {
        translate_passage(&mut f, llm.clone())?;
        Ok((f, StepOutcome::Next))
    };
    let save = |mut f: PassageFlow| -> Result<(PassageFlow, StepOutcome), AppError> {
        let conn = super::db::open(std::path::Path::new(&f.db)).map_err(AiError::from)?;
        f.saved = save_passage(&conn, &f.req, &f.positions, &f.out)?;
        Ok((f, StepOutcome::Done))
    };
    ai_kit::Flow {
        name: "translate_passage",
        steps: vec![
            Box::new(StateStep::new("recall", STATE, recall)),
            Box::new(StateStep::new("translate", STATE, translate)),
            Box::new(StateStep::new("save", STATE, save)),
        ],
    }
}

impl PassageFlow {
    fn memory(&self) -> LegacyBookMemory {
        LegacyBookMemory::new(std::path::Path::new(&self.db))
    }

    fn at(&self) -> MemoryAt {
        MemoryAt {
            novel_id: self.req.novel_id,
            chapter_id: self.req.chapter_id,
            lang: self.req.lang.clone(),
        }
    }
}

/// The recall step of a passage, as a chapter's without the LLM.
fn recall_passage(f: &mut PassageFlow) -> Result<(), AppError> {
    let text = f.paras.join("\n\n");
    f.notes = f
        .memory()
        .recall(&f.at(), &text, &f.genre, &f.terms, None)?;
    Ok(())
}

/// The translate step of a passage: one request with the tools, else as text (the
/// facts after `WIKI_MARK`), a reply that talks to the user asked once more.
fn translate_passage(f: &mut PassageFlow, llm: Arc<dyn Chat>) -> Result<(), AiError> {
    let base = translate_prompt(AUTO, &f.req.lang, &f.req.style, &f.terms, "")
        + &book_rules(&f.genre, &f.req.lang, &f.instructions);
    let (memory, at) = (Arc::new(f.memory()), f.at());
    let prompt = |part: &str| {
        let mut s = format!("{base}{}", memory.hints(&at, &f.notes, part, false));
        if let Some(c) = &f.before {
            s.push_str(&context_prompt(c));
        }
        s
    };
    let (m1, a1, model) = (memory.clone(), at.clone(), llm.clone());
    let (m2, a2) = (memory.clone(), at.clone());
    let tools = PartTools::new(
        &f.genre,
        Arc::new(move |q: &str| m1.lookup(&a1, model.as_ref(), q)),
        Arc::new(move |facts: &str| m2.keep_part(&a2, facts)),
    );
    let extract = memory.facts_prompt(&f.genre);
    let paras: Vec<&str> = f.paras.iter().map(String::as_str).collect();
    let reply = answer_part(llm.as_ref(), &prompt, &extract, &paras, Some(&tools))?;
    let (body, _) = split_reply(&reply);
    let body = clean(body);
    f.out = fit(reply_paragraphs(&body, paras.len()), paras.len());
    Ok(())
}

/// Writes a passage's paragraphs at their positions when the chapter has a published
/// AI text in that language and style; returns whether it did.
fn save_passage(
    conn: &Connection,
    req: &PassageRequest,
    positions: &[i64],
    out: &[String],
) -> Result<bool, AiError> {
    let at = ChapterVersion {
        chapter_id: req.chapter_id,
        lang: req.lang.clone(),
        style: req.style.clone(),
    };
    let blocks: Vec<(i64, String)> = positions.iter().copied().zip(out.iter().cloned()).collect();
    with_texts(file_of(conn), |r| async move {
        r.patch_published(&at, &blocks).await
    })
}

/// Takes the LLM settings and the AI queue out of a copy about to be synced.
pub fn strip(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "delete from llm_config; delete from ai_jobs; delete from ai_parts; delete from ai_books;
         delete from wiki_merge_blocks;",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bennovel_core::modules::translate::parts::{run_parts, PartRun, Parts, SystemPrompt};
    use bennovel_core::modules::translate::reply_text::split_paragraphs;
    use bennovel_core::modules::translate::reply_text::WIKI_MARK;
    use bennovel_core::modules::translate::PARALLEL_DEFAULT;
    use bennovel_core::modules::translate::{TranslationRepo, Version};
    use bennovel_infra::modules::translate::SeaOrmTranslationRepo;
    use std::sync::atomic::AtomicBool;

    use bennovel_core::modules::translate::parts::{Progress, CHUNK_CHARS};
    use bennovel_core::modules::wiki::flows::learn_prompts::{PART_FACTS, PART_LOOKUP, PART_TEXT};
    use std::sync::atomic::Ordering;

    /// `run_parts` with the parts asked as text, `PARALLEL_DEFAULT` at a time.
    fn run_chunks(
        llm: Arc<dyn Chat>,
        system: &str,
        paragraphs: &[String],
        title: Option<(String, String)>,
        progress: Option<Progress>,
    ) -> Result<Parts, AiError> {
        let run = PartRun {
            title,
            progress,
            parallel: PARALLEL_DEFAULT,
            ..PartRun::new(fixed(system))
        };
        block_on(run_parts(llm, paragraphs, &run, None::<&()>))
    }

    /// `run_parts` with the extract prompt, tools and threads given.
    fn run_chunks_with(
        llm: Arc<dyn Chat>,
        extract: &str,
        tools: Option<Arc<PartTools>>,
        paragraphs: &[String],
        parallel: usize,
    ) -> Result<Parts, AiError> {
        let run = PartRun {
            extract: extract.to_string(),
            tools,
            parallel,
            ..PartRun::new(fixed("sys"))
        };
        block_on(run_parts(llm, paragraphs, &run, None::<&()>))
    }

    /// The same system prompt for every part.
    fn fixed(system: &str) -> SystemPrompt {
        let system = system.to_string();
        Arc::new(move |_: &str| system.clone())
    }

    fn block_on<T>(
        work: impl std::future::Future<Output = Result<T, AppError>>,
    ) -> Result<T, AiError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        Ok(runtime.block_on(work)?)
    }

    /// What the core translation repo reads from the library file `conn` is on.
    fn from_core<T: Send, Fut: std::future::Future<Output = Result<T, AppError>>>(
        conn: &Connection,
        read: impl FnOnce(SeaOrmTranslationRepo) -> Fut + Send,
    ) -> T {
        let path = std::path::Path::new(conn.path().unwrap());
        crate::shared::block_on_library(path, |db| read(SeaOrmTranslationRepo::new(db))).unwrap()
    }
    use bennovel_core::modules::translate::flows::prompts::genre_rules;
    use bennovel_core::modules::translate::langs::already_in;
    use bennovel_core::modules::translate::reply_text::CONTEXT_CHARS;
    use std::sync::Mutex;

    /// Answers like a model: the language code, or the text with a tag.
    pub struct Fake {
        pub detect: &'static str,
        pub calls: Mutex<Vec<(String, String)>>,
    }

    impl Fake {
        pub fn new(detect: &'static str) -> Self {
            Self {
                detect,
                calls: Mutex::new(Vec::new()),
            }
        }
        pub fn count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl Chat for Fake {
        fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
            self.calls
                .lock()
                .unwrap()
                .push((system.into(), user.into()));
            // The model finds the language itself: a text already in the target
            // language is rewritten, any other is translated.
            let target = if system.contains("Tự xác định ngôn ngữ gốc") {
                Some("vi")
            } else if system.contains("Find the language of the user's text yourself") {
                Some("en")
            } else {
                None
            };
            let rewrite = match target {
                Some(t) => t == self.detect,
                None => system.contains("editor") || system.contains("biên tập viên"),
            };
            Ok(if rewrite {
                split_paragraphs(user)
                    .iter()
                    .map(|p| format!("[re] {p}"))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            } else {
                format!(
                    "```\n{}\n```",
                    split_paragraphs(user)
                        .iter()
                        .map(|p| format!("[tr] {p}"))
                        .collect::<Vec<_>>()
                        .join("\n\n")
                )
            })
        }
        fn model(&self) -> &str {
            "fake-1"
        }
    }

    /// `Fake`, counting the requests in flight at the same time.
    struct Busy {
        inner: Fake,
        now: std::sync::atomic::AtomicUsize,
        most: std::sync::atomic::AtomicUsize,
    }

    impl Chat for Busy {
        fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
            let n = self.now.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(n, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(30));
            let r = self.inner.chat(system, user);
            self.now.fetch_sub(1, Ordering::SeqCst);
            r
        }
        fn model(&self) -> &str {
            "fake-1"
        }
    }

    #[test]
    fn as_many_parts_as_the_setting_go_to_the_llm_at_once() {
        let paragraphs: Vec<String> = (0..8)
            .map(|i| format!("Part {i}. {}", "word ".repeat(CHUNK_CHARS / 5)))
            .collect();
        for want in [1, 2, 5] {
            let llm = Arc::new(Busy {
                inner: Fake::new("vi"),
                now: Default::default(),
                most: Default::default(),
            });
            let (out, _, _) = run_chunks_with(llm.clone(), "", None, &paragraphs, want).unwrap();
            assert_eq!(out.len(), paragraphs.len());
            assert_eq!(llm.most.load(Ordering::SeqCst), want, "{want}");
        }
    }

    pub fn book(name: &str) -> (Connection, i64) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("bennovel-ai-{name}-{nanos}"));
        let conn = super::super::db::open(&dir.join("lib.sqlite3")).unwrap();
        conn.execute_batch(
            "insert into authors (id, slug, name) values (1, 'a', 'A');
             insert into novels (id, slug, author_id, original_lang, chapter_count, book_key) values (1, 'b', 1, 'en', 2, 'k');
             insert into novel_translations (novel_id, lang, title) values (1, 'en', 'Book');
             insert into chapters (id, novel_id, number) values (10, 1, 1), (11, 1, 2);
             insert into chapter_translations (chapter_id, lang, source, state, title, content) values
               (10, 'en', 'original', 'published', 'Chapter 1', 'Once upon a time.\n\n\u{FFFC}pic1\n\nThe end.'),
               (11, 'en', 'original', 'published', 'Chapter 2', 'Second chapter.');
             insert into wiki_books (novel_id, auto) values (1, 0);",
        )
        .unwrap();
        (conn, 1)
    }

    fn req(chapter_id: i64, lang: &str) -> Request {
        Request {
            novel_id: 1,
            chapter_id,
            lang: lang.into(),
            style: "natural".into(),
            glossary: true,
        }
    }

    fn passage_req(shown: Vec<usize>, from_ai: bool) -> PassageRequest {
        PassageRequest {
            novel_id: 1,
            chapter_id: 10,
            lang: "vi".into(),
            style: "natural".into(),
            glossary: true,
            shown,
            from_ai,
        }
    }

    #[test]
    fn a_selected_passage_is_translated_whole_from_the_original() {
        let (conn, _) = book("passage");
        let llm = std::sync::Arc::new(Fake::new("en"));
        // Read raw: the third block, the paragraph before it as context; nothing is
        // written while the chapter has no AI text.
        let p = passage(&conn, llm.clone(), &passage_req(vec![2], false)).unwrap();
        assert_eq!(p.positions, vec![2]);
        assert_eq!(p.paragraphs, vec!["[tr] The end."]);
        assert!(!p.saved);
        {
            let calls = llm.calls.lock().unwrap();
            let (system, user) = calls.last().unwrap();
            assert_eq!(user, "The end.");
            assert!(system.contains("Once upon a time.") && system.contains("do not translate"));
        }
        assert!(get(&conn, 10, "vi", "natural").unwrap().is_none());
        // A picture selected with text is left as it is.
        let p = passage(&conn, llm.clone(), &passage_req(vec![0, 1, 2], false)).unwrap();
        assert_eq!(p.positions, vec![0, 2]);
        assert_eq!(
            p.paragraphs,
            vec!["[tr] Once upon a time.", "[tr] The end."]
        );
        assert!(passage(&conn, llm.clone(), &passage_req(vec![1], false)).is_err());

        // Read in the AI text: its paragraph is replaced where it stands, the original
        // being what is sent.
        run(&conn, std::sync::Arc::new(Fake::new("en")), req(10, "vi")).unwrap();
        super::super::segments::put(&conn, 10, "vi", Some("natural"), 2, &["Cũ."]).unwrap();
        let p = passage(&conn, llm.clone(), &passage_req(vec![2], true)).unwrap();
        assert!(p.saved);
        assert_eq!(llm.calls.lock().unwrap().last().unwrap().1, "The end.");
        assert_eq!(
            get(&conn, 10, "vi", "natural").unwrap().unwrap().paragraphs,
            vec!["[tr] Once upon a time.", "\u{FFFC}pic1", "[tr] The end."]
        );
    }

    #[test]
    fn translates_when_the_language_differs() {
        let (conn, _) = book("tr");
        let llm = std::sync::Arc::new(Fake::new("en"));
        let out = run(&conn, llm.clone(), req(10, "vi")).unwrap();
        assert_eq!(out.mode, Mode::Translate);
        assert_eq!(
            out.paragraphs,
            vec!["[tr] Once upon a time.", "\u{FFFC}pic1", "[tr] The end."]
        );
        assert_eq!(out.title, "[tr] Chapter 1");
        // Two chunks around the picture + title: the language is not asked apart.
        assert_eq!(llm.count(), 3);
        let saved = get(&conn, 10, "vi", "natural").unwrap().unwrap();
        assert_eq!(saved.paragraphs, out.paragraphs);
        assert_eq!(saved.model.as_deref(), Some("fake-1"));
        run(&conn, llm.clone(), req(11, "vi")).unwrap();
        assert_eq!(llm.count(), 5);
        // Each chapter carries its own mark.
        assert_eq!(
            from_core(&conn, |r| async move { r.marks(1).await })
                .iter()
                .map(|m| (m.index, m.lang.as_str()))
                .collect::<Vec<_>>(),
            vec![(0, "vi"), (1, "vi")]
        );
        assert_eq!(
            from_core(&conn, |r| async move { r.versions(1).await }),
            vec![Version {
                lang: "vi".into(),
                style: "natural".into(),
                chapters: 2
            }]
        );
    }

    #[test]
    fn rewrites_the_original_when_the_language_matches() {
        let (conn, _) = book("re");
        let llm = std::sync::Arc::new(Fake::new("en"));
        // The model finds the text is already in English and rewrites it, in the
        // same request that would translate it.
        let out = run(&conn, llm.clone(), req(11, "en")).unwrap();
        assert_eq!(out.paragraphs, vec!["[re] Second chapter."]);
        // Again: the input is still the original, not the rewrite.
        let again = run(&conn, llm.clone(), req(11, "en")).unwrap();
        assert_eq!(again.paragraphs, vec!["[re] Second chapter."]);
        // The reader's original text is untouched.
        let original: String = conn
            .query_row("select content from chapter_translations where chapter_id = 11 and source = 'original'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(original, "Second chapter.");
        // The rewrite is its own segments, with the language and style.
        assert_eq!(
            super::super::segments::paragraphs(&conn, 11, "en", Some("natural")).unwrap(),
            vec!["[re] Second chapter."]
        );
    }

    #[test]
    fn strip_forgets_the_llm() {
        let (conn, _) = book("strip");
        super::super::llm::save(
            &conn,
            Some(&super::super::llm::Config {
                provider: "custom".into(),
                base_url: "http://x/v1/".into(),
                api_key: "sk".into(),
                model: "m".into(),
            }),
        )
        .unwrap();
        assert!(super::super::llm::settings(&conn).unwrap().unwrap().has_key);
        strip(&conn).unwrap();
        assert!(super::super::llm::load(&conn).unwrap().is_none());
    }

    struct Refused;
    impl Chat for Refused {
        fn chat(&self, _: &str, _: &str) -> Result<String, AiError> {
            Err(AiError::Auth("bad key".into()))
        }
        fn model(&self) -> &str {
            "x"
        }
    }

    #[test]
    fn an_llm_error_comes_out_of_the_graph_as_it_was() {
        let (conn, _) = book("err");
        match run(&conn, std::sync::Arc::new(Refused), req(10, "vi")) {
            Err(AiError::Auth(m)) => assert_eq!(m, "bad key"),
            other => panic!("{other:?}"),
        }
        assert!(get(&conn, 10, "vi", "natural").unwrap().is_none());
    }

    #[test]
    fn translates_chapter_after_chapter_from_the_app_runtime() {
        // As the app does it: each request on a blocking thread of the async runtime.
        let (conn, _) = book("rt");
        let db = conn.path().unwrap().to_string();
        let llm = std::sync::Arc::new(Fake::new("en"));
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        for chapter in [10, 11, 10] {
            let (db, llm) = (db.clone(), llm.clone());
            let out = rt
                .block_on(async move {
                    tokio::task::spawn_blocking(move || {
                        let conn = super::super::db::open(std::path::Path::new(&db)).unwrap();
                        run(&conn, llm, req(chapter, "vi"))
                    })
                    .await
                })
                .unwrap()
                .unwrap();
            assert!(out.paragraphs[0].starts_with("[tr] "));
        }
        assert_eq!(
            from_core(&conn, |r| async move { r.marks(1).await }).len(),
            2
        );
    }

    #[test]
    fn a_books_genre_and_instructions_go_in_its_prompts() {
        let rules = book_rules("xianxia", "vi", "Gọi nhân vật chính là \"Lâm thiếu\".");
        assert!(rules.contains("đạo hữu") && rules.contains("Lâm thiếu"));
        assert_eq!(book_rules("", "vi", ""), "");
        // Non-fiction keeps the English names, in the wiki's rules too.
        assert!(book_rules("nonfiction", "vi", "").contains("tên gốc tiếng Anh"));
        assert!(
            super::super::wiki::extract_prompt("vi", WIKI_MARK, "nonfiction")
                .contains("tên gốc tiếng Anh")
        );
        for g in bennovel_core::modules::translate::langs::GENRES {
            assert!(!genre_rules(g, "vi").is_empty() && !genre_rules(g, "en").is_empty());
        }
    }

    #[test]
    fn the_wiki_goes_in_the_prompt_and_learns_from_the_chapter() {
        let (conn, _) = book("wiki");
        super::super::wiki::set_auto(&conn, 1, true).unwrap();
        conn.execute(
            "insert into wiki_entries (uid, novel_id, kind, name, names, updated_at)
             values ('u1', 1, 'term', 'Second', '{\"vi\":\"Thứ Hai\"}', 1)",
            [],
        )
        .unwrap();
        let llm = std::sync::Arc::new(Fake::new("en"));
        run(&conn, llm.clone(), req(11, "vi")).unwrap();
        let calls = llm.calls.lock().unwrap();
        let translate = calls.iter().find(|(s, _)| s.contains("dịch giả")).unwrap();
        assert!(translate.0.contains("- Second → Thứ Hai (thuật ngữ)"));
        // Fake has no tools, so the wiki was asked for as JSON after the translation.
        assert!(calls.last().unwrap().0.contains("JSON"));
        drop(calls);
        let done: i64 = conn
            .query_row(
                "select count(*) from wiki_chapters where chapter_id = 11",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(done, 1);
    }

    /// Translates and adds the facts after the mark when the prompt asks for them.
    struct Both(Fake);
    impl Chat for Both {
        fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
            let reply = self.0.chat(system, user)?;
            Ok(if system.contains(WIKI_MARK) {
                format!("{reply}\n{WIKI_MARK}\n{{\"entries\": [{{\"name\": \"Lina\", \"kind\": \"character\", \"translated\": \"Lina\"}}], \"relations\": []}}")
            } else {
                reply
            })
        }
        fn model(&self) -> &str {
            "both-1"
        }
    }

    #[test]
    fn the_wiki_queue_learns_what_the_translation_queue_left() {
        let (conn, novel) = book("later");
        super::super::wiki::set_auto(&conn, novel, true).unwrap();
        let llm = Arc::new(Both(Fake::new("en")));
        let hooks = Hooks {
            learn_found_later: true,
            ..Default::default()
        };
        run_with(&conn, llm.clone(), req(11, "vi"), hooks).unwrap();
        // The names went in as soon as the part brought them; the chapter is read in
        // by the wiki queue.
        assert_eq!(
            super::super::wiki::entries(&conn, novel).unwrap()[0].name,
            "Lina"
        );
        let before = llm.0.count();
        assert_eq!(
            super::super::wiki::learn_pending(&conn).unwrap(),
            vec![(novel, 1)]
        );
        assert_eq!(llm.0.count(), before);
        assert_eq!(
            super::super::wiki::entries(&conn, novel).unwrap()[0].name,
            "Lina"
        );
        // Nothing is left for the next turn.
        assert!(super::super::wiki::learn_pending(&conn).unwrap().is_empty());
    }

    #[test]
    fn the_wiki_learns_from_facts_the_translation_requests_bring() {
        let (conn, novel) = book("found");
        let llm = Arc::new(Both(Fake::new("en")));
        let names = || -> Vec<String> {
            super::super::wiki::entries(&conn, novel)
                .unwrap()
                .into_iter()
                .map(|e| e.name)
                .collect()
        };
        // The wiki off: the facts are kept with the chapter, the wiki stays empty.
        let out = run(&conn, llm.clone(), req(11, "vi")).unwrap();
        assert_eq!(out.paragraphs, vec!["[tr] Second chapter."]);
        assert!(names().is_empty());
        // Turned on: the kept facts go in with no request.
        super::super::wiki::set_auto(&conn, novel, true).unwrap();
        let before = llm.0.count();
        assert_eq!(super::super::wiki::learn_kept(&conn, novel).unwrap(), 1);
        assert_eq!(names(), vec!["Lina"]);
        assert_eq!(llm.0.count(), before);
        // On while translating: the same requests bring the facts, none is made to learn.
        let out = run(&conn, llm.clone(), req(10, "vi")).unwrap();
        assert_eq!(
            out.paragraphs,
            vec!["[tr] Once upon a time.", "\u{FFFC}pic1", "[tr] The end."]
        );
        // Two text parts and the title.
        assert_eq!(llm.0.count() - before, 3);
        assert_eq!(names(), vec!["Lina"]);
        let learnt: i64 = conn
            .query_row("select count(*) from wiki_chapters", [], |r| r.get(0))
            .unwrap();
        assert_eq!(learnt, 2);
    }

    #[test]
    fn long_chapters_go_in_parts_at_once_and_come_back_in_order() {
        let paragraphs: Vec<String> = (0..12)
            .map(|i| format!("p{i} {}", "x".repeat(1200)))
            .chain(std::iter::once("\u{FFFC}pic".to_string()))
            .chain(std::iter::once("last".to_string()))
            .collect();
        let llm = Arc::new(Fake::new("en"));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let progress = move |done: usize, total: usize| log.lock().unwrap().push((done, total));
        let (out, title, _) = run_chunks(
            llm.clone(),
            "novel translator",
            &paragraphs,
            Some(("title".into(), "Chapter 1".into())),
            Some(Arc::new(progress)),
        )
        .unwrap();
        let want: Vec<String> = paragraphs
            .iter()
            .map(|p| {
                if p.starts_with(IMAGE_MARK) {
                    p.clone()
                } else {
                    format!("[tr] {p}")
                }
            })
            .collect();
        assert_eq!(out, want);
        assert_eq!(title.as_deref(), Some("```\n[tr] Chapter 1\n```"));
        // 12 long paragraphs make 6 parts, the last line a 7th, plus the title.
        assert_eq!(llm.count(), 8);
        assert_eq!(seen.lock().unwrap().last(), Some(&(8, 8)));
    }

    #[test]
    fn a_failed_part_fails_the_chapter() {
        struct Down;
        impl Chat for Down {
            fn chat(&self, _: &str, _: &str) -> Result<String, AiError> {
                Err(AiError::Timeout)
            }
            fn model(&self) -> &str {
                "down"
            }
        }
        let paragraphs = vec!["a".to_string(), "b".to_string()];
        assert!(matches!(
            run_chunks(Arc::new(Down), "x", &paragraphs, None, None),
            Err(AiError::Timeout)
        ));
    }

    /// Translates like `Fake`, but the part with "p4" fails once the others are back.
    struct Flaky(Fake);
    impl Chat for Flaky {
        fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
            if user.contains("p4 ") {
                std::thread::sleep(std::time::Duration::from_millis(150));
                return Err(AiError::Http(400, "bad part".into()));
            }
            self.0.chat(system, user)
        }
        fn model(&self) -> &str {
            "flaky"
        }
    }

    /// A chapter of three parts (two long paragraphs each).
    fn long_chapter(conn: &Connection) -> i64 {
        let content: Vec<String> = (0..6)
            .map(|i| format!("p{i} {}", "x".repeat(1200)))
            .collect();
        conn.execute(
            "insert into chapters (id, novel_id, number) values (12, 1, 3)",
            [],
        )
        .unwrap();
        conn.execute(
            "insert into chapter_translations (chapter_id, lang, source, state, title, content)
             values (12, 'en', 'original', 'published', 'Chapter 3', ?1)",
            [content.join("\n\n")],
        )
        .unwrap();
        12
    }

    fn kept_parts(conn: &Connection) -> i64 {
        conn.query_row("select count(*) from ai_parts", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn a_failed_chapter_keeps_its_parts_and_carries_on_from_them() {
        let (conn, _) = book("parts");
        let chapter = long_chapter(&conn);
        let flaky = Arc::new(Flaky(Fake::new("en")));
        assert!(matches!(
            run(&conn, flaky, req(chapter, "vi")),
            Err(AiError::Http(400, _))
        ));
        // The two other parts and the title came back and are kept.
        assert_eq!(kept_parts(&conn), 3);
        assert!(get(&conn, chapter, "vi", "natural").unwrap().is_none());
        // Their blocks are already segments of the translation, each at the position
        // of the raw segment it translates; the failed part's two are still to come.
        let stored = |conn: &Connection| -> (String, Vec<(i64, String)>) {
            let state: String = conn
                .query_row(
                    "select state from chapter_translations where chapter_id = ?1 and source = 'ai'",
                    [chapter],
                    |r| r.get(0),
                )
                .unwrap();
            let segments = conn
                .prepare(
                    "select position, content from segments
                     where chapter_id = ?1 and lang = 'vi' and style = 'natural' order by position",
                )
                .unwrap()
                .query_map([chapter], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            (state, segments)
        };
        let (state, segments) = stored(&conn);
        assert_eq!(state, "draft");
        assert_eq!(
            segments.iter().map(|s| s.0).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
        for (position, content) in &segments {
            assert!(
                content.starts_with(&format!("[\"[tr] p{position} ")),
                "{content}"
            );
        }
        assert!(from_core(&conn, |r| async move { r.versions(1).await }).is_empty());
        // What the reader reads live: the paragraphs back so far, each with its place.
        let (_, so_far) = from_core(
            &conn,
            |r| async move { r.draft(chapter, "vi", "natural").await },
        )
        .unwrap();
        assert_eq!(so_far.len(), 4);
        assert_eq!(so_far[0].0, 0);
        assert!(so_far[0].1.starts_with("[tr] p0 "), "{so_far:?}");

        let llm = Arc::new(Fake::new("en"));
        let out = run(&conn, llm.clone(), req(chapter, "vi")).unwrap();
        let (state, segments) = stored(&conn);
        assert_eq!(state, "published");
        assert_eq!(
            segments.iter().map(|s| s.0).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4, 5]
        );
        // Only the failed part went to the LLM again.
        let asked: Vec<String> = llm
            .calls
            .lock()
            .unwrap()
            .iter()
            .map(|(_, user)| user.clone())
            .collect();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].starts_with("p4 "));
        assert_eq!(out.paragraphs.len(), 6);
        assert!(out.paragraphs.iter().all(|p| p.starts_with("[tr] p")));
        assert_eq!(out.title, "[tr] Chapter 3");
        // Saved: the parts are not kept any more.
        assert_eq!(kept_parts(&conn), 0);
    }

    #[test]
    fn a_stopped_chapter_sends_nothing_more() {
        let (conn, _) = book("stop");
        let chapter = long_chapter(&conn);
        let llm = Arc::new(Fake::new("en"));
        let hooks = Hooks {
            stop: Some(Arc::new(AtomicBool::new(true))),
            ..Default::default()
        };
        assert!(matches!(
            run_with(&conn, llm.clone(), req(chapter, "vi"), hooks),
            Err(AiError::Stopped)
        ));
        assert!(llm.calls.lock().unwrap().is_empty());
        assert!(get(&conn, chapter, "vi", "natural").unwrap().is_none());
    }

    #[test]
    fn each_part_gets_the_end_of_the_part_before() {
        let paragraphs: Vec<String> = (0..4)
            .map(|i| format!("p{i} {}", "x".repeat(1500)))
            .collect();
        let llm = Arc::new(Fake::new("en"));
        run_chunks(llm.clone(), "novel translator", &paragraphs, None, None).unwrap();
        let calls = llm.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        let first = calls.iter().find(|(_, u)| u.starts_with("p0")).unwrap();
        let second = calls.iter().find(|(_, u)| u.starts_with("p2")).unwrap();
        assert!(!first.0.contains("<<<"));
        // The second part sees the end of p1, not p1 itself in full.
        assert!(second
            .0
            .contains(&format!("<<<\n{}\n>>>", "x".repeat(CONTEXT_CHARS))));
        assert!(!second.1.contains("p1"));
    }

    /// Cuts every reply off when it was asked for more than `max` characters.
    struct Short {
        max: usize,
        calls: Mutex<Vec<String>>,
    }
    impl Chat for Short {
        fn chat(&self, _: &str, user: &str) -> Result<String, AiError> {
            self.calls.lock().unwrap().push(user.to_string());
            let reply = split_paragraphs(user)
                .iter()
                .map(|p| format!("[tr] {p}"))
                .collect::<Vec<_>>()
                .join("\n\n")
                + &format!("\n{WIKI_MARK}\n{{}}");
            if user.chars().count() > self.max {
                Err(AiError::Truncated(
                    reply.chars().take(self.max / 2).collect(),
                ))
            } else {
                Ok(reply)
            }
        }
        fn model(&self) -> &str {
            "short"
        }
    }

    #[test]
    fn a_cut_off_reply_is_asked_again_in_halves() {
        let paragraphs: Vec<String> = (0..6)
            .map(|i| format!("p{i} {}", "y".repeat(500)))
            .collect();
        let llm = Arc::new(Short {
            max: 1200,
            calls: Mutex::new(Vec::new()),
        });
        let (out, _, found) = run_chunks(llm.clone(), "t", &paragraphs, None, None).unwrap();
        let want: Vec<String> = paragraphs.iter().map(|p| format!("[tr] {p}")).collect();
        assert_eq!(out, want);
        // One part, cut; its halves (3 paragraphs) cut again; then 4 pieces of 1-2.
        assert!(llm.calls.lock().unwrap().len() > 1);
        assert_eq!(found.len(), 1);
        assert!(found[0].matches("{}").count() >= 2);
    }

    #[test]
    fn a_long_paragraph_cut_off_is_split_between_sentences() {
        let sentence = format!("{}. ", "z".repeat(99));
        let long = sentence.repeat(10).trim().to_string();
        let llm = Arc::new(Short {
            max: 600,
            calls: Mutex::new(Vec::new()),
        });
        let (out, _, _) =
            run_chunks(llm.clone(), "t", std::slice::from_ref(&long), None, None).unwrap();
        assert_eq!(out.len(), 1, "still one paragraph: {out:?}");
        assert_eq!(out[0].replace("[tr] ", ""), long);
        // Too short to cut: the error stands.
        let llm = Arc::new(Short {
            max: 10,
            calls: Mutex::new(Vec::new()),
        });
        assert!(matches!(
            run_chunks(
                llm.clone(),
                "t",
                &["a b c d e f g h i j k l".into()],
                None,
                None
            ),
            Err(AiError::Truncated(_))
        ));
    }

    /// Answers tool requests from a script, one reply per request, and text requests
    /// as "[txt] …".
    struct Tooly {
        script: Mutex<std::collections::VecDeque<Result<serde_json::Value, AiError>>>,
        asked: Mutex<Vec<Vec<serde_json::Value>>>,
        texts: Mutex<usize>,
    }

    impl Tooly {
        fn new(script: Vec<Result<serde_json::Value, AiError>>) -> Self {
            Tooly {
                script: Mutex::new(script.into()),
                asked: Mutex::new(Vec::new()),
                texts: Mutex::new(0),
            }
        }
    }

    impl Chat for Tooly {
        fn chat(&self, _: &str, user: &str) -> Result<String, AiError> {
            *self.texts.lock().unwrap() += 1;
            Ok(user
                .split("\n\n")
                .map(|p| format!("[txt] {p}"))
                .collect::<Vec<_>>()
                .join("\n\n"))
        }
        fn model(&self) -> &str {
            "tooly"
        }
        fn chat_tools_with(
            &self,
            messages: &[serde_json::Value],
            _: &serde_json::Value,
            _: &serde_json::Value,
        ) -> Result<serde_json::Value, AiError> {
            self.asked.lock().unwrap().push(messages.to_vec());
            self.script
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(AiError::Empty))
        }
    }

    fn call(id: &str, name: &str, args: serde_json::Value) -> serde_json::Value {
        serde_json::json!({ "id": id, "type": "function",
            "function": { "name": name, "arguments": args.to_string() } })
    }

    fn calls(list: Vec<serde_json::Value>) -> Result<serde_json::Value, AiError> {
        Ok(serde_json::json!({ "role": "assistant", "content": null, "tool_calls": list }))
    }

    fn tools_with(lookup: impl Fn(&str) -> String + Send + Sync + 'static) -> Arc<PartTools> {
        Arc::new(PartTools::new("", Arc::new(lookup), Arc::new(|_| {})))
    }

    #[test]
    fn a_part_comes_back_through_the_tools_in_one_request() {
        let paragraphs = vec![
            "Trần Bình An đối với Tề tiên sinh nói.".to_string(),
            "Hắn đi.".to_string(),
        ];
        let facts =
            serde_json::json!({ "entries": [{ "name": "Tề tiên sinh", "kind": "character" }] });
        let llm = Arc::new(Tooly::new(vec![calls(vec![
            call(
                "c1",
                "process_content",
                serde_json::json!({ "paragraphs": ["Trần Bình An nói với Tề tiên sinh.", "Hắn rời đi."] }),
            ),
            call("c2", "process_wiki", facts.clone()),
        ])]));
        let lookup = |_: &str| "[]".to_string();
        let tools = tools_with(lookup);
        let (out, _, found) = run_chunks_with(
            llm.clone(),
            "EXTRACT",
            Some(tools.clone()),
            &paragraphs,
            PARALLEL_DEFAULT,
        )
        .unwrap();
        assert_eq!(
            out,
            vec!["Trần Bình An nói với Tề tiên sinh.", "Hắn rời đi."]
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].trim(), facts.to_string());
        // One request, no text request; the prompt says how to answer, not the JSON way.
        let asked = llm.asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert_eq!(*llm.texts.lock().unwrap(), 0);
        let system = asked[0][0]["content"].as_str().unwrap();
        assert!(system.starts_with("sys") && system.contains("process_content"));
        assert!(!system.contains("EXTRACT"));
    }

    #[test]
    fn a_name_looked_up_is_answered_and_the_part_asked_again() {
        let paragraphs = vec!["Tề tiên sinh cười.".to_string()];
        let llm = Arc::new(Tooly::new(vec![
            calls(vec![call(
                "t1",
                "lookup_wiki",
                serde_json::json!({ "name": "Tề tiên sinh" }),
            )]),
            calls(vec![call(
                "c1",
                "process_content",
                serde_json::json!({ "paragraphs": ["Tề tiên sinh mỉm cười."] }),
            )]),
        ]));
        let asked_for = Arc::new(Mutex::new(Vec::<String>::new()));
        let into = asked_for.clone();
        let lookup = move |q: &str| {
            into.lock().unwrap().push(q.to_string());
            r#"[{"name":"Tề Tĩnh Xuân","aliases":["Tề tiên sinh"]}]"#.to_string()
        };
        let tools = tools_with(lookup);
        let (out, _, found) = run_chunks_with(
            llm.clone(),
            "",
            Some(tools.clone()),
            &paragraphs,
            PARALLEL_DEFAULT,
        )
        .unwrap();
        assert_eq!(out, vec!["Tề tiên sinh mỉm cười."]);
        assert!(found.is_empty());
        assert_eq!(*asked_for.lock().unwrap(), vec!["Tề tiên sinh"]);
        // The second request carries the call and its answer.
        let asked = llm.asked.lock().unwrap();
        assert_eq!(asked.len(), 2);
        let second = &asked[1];
        assert_eq!(second.len(), 4);
        assert_eq!(second[3]["role"], "tool");
        assert_eq!(second[3]["tool_call_id"], "t1");
        assert!(second[3]["content"]
            .as_str()
            .unwrap()
            .contains("Tề Tĩnh Xuân"));
    }

    #[test]
    fn without_tools_the_parts_are_asked_as_text() {
        let paragraphs = vec!["Một.".to_string(), "Hai.".to_string()];
        // The API refuses tools: the part is asked as text, and tools stay off.
        let llm = Arc::new(Tooly::new(vec![Err(AiError::Http(400, "tools".into()))]));
        let lookup = |_: &str| "[]".to_string();
        let tools = tools_with(lookup);
        let (out, _, _) = run_chunks_with(
            llm.clone(),
            "EXTRACT",
            Some(tools.clone()),
            &paragraphs,
            PARALLEL_DEFAULT,
        )
        .unwrap();
        assert_eq!(out, vec!["[txt] Một.", "[txt] Hai."]);
        assert!(tools.off.load(Ordering::SeqCst));
        assert_eq!(*llm.texts.lock().unwrap(), 1);
        // A reply in words instead of the tool is the text, as a text answer is.
        let llm = Arc::new(Tooly::new(vec![Ok(
            serde_json::json!({ "role": "assistant", "content": "Một!\n\nHai!" }),
        )]));
        let tools = tools_with(lookup);
        let (out, _, _) = run_chunks_with(
            llm.clone(),
            "",
            Some(tools.clone()),
            &paragraphs,
            PARALLEL_DEFAULT,
        )
        .unwrap();
        assert_eq!(out, vec!["Một!", "Hai!"]);
        // Arguments that are not JSON: asked again as text.
        let llm = Arc::new(Tooly::new(vec![calls(vec![
            serde_json::json!({ "id": "x", "function": { "name": "process_content", "arguments": "{\"paragraphs\": [\"cut" } }),
        ])]));
        let tools = tools_with(lookup);
        let (out, _, _) = run_chunks_with(
            llm.clone(),
            "",
            Some(tools.clone()),
            &paragraphs,
            PARALLEL_DEFAULT,
        )
        .unwrap();
        assert_eq!(out, vec!["[txt] Một.", "[txt] Hai."]);
    }

    #[test]
    fn rewriting_is_for_vietnamese_only() {
        assert!(already_in(
            "en",
            "The old man poured him another cup of tea and smiled."
        ));
        assert!(!already_in(
            "en",
            "Ông lão rót thêm cho hắn một chén trà rồi mỉm cười."
        ));
        assert!(!already_in("en", "老人又给他倒了一杯茶。"));
        assert!(!already_in("vi", "Ông lão rót thêm cho hắn một chén trà."));
        // An English book asked for English is not sent, as a chapter or a passage.
        let (conn, _) = book("vi-only");
        let llm = std::sync::Arc::new(Fake::new("en"));
        assert!(matches!(
            run(&conn, llm.clone(), req(10, "en")),
            Err(AiError::RewriteViOnly)
        ));
        let mut en = passage_req(vec![2], false);
        en.lang = "en".into();
        assert!(matches!(
            passage(&conn, llm.clone(), &en),
            Err(AiError::RewriteViOnly)
        ));
        assert!(matches!(
            check_rewrite_chapter(&conn, 10, "en"),
            Err(AiError::RewriteViOnly)
        ));
        assert!(llm.calls.lock().unwrap().is_empty());
        // Into Vietnamese it goes on.
        assert!(passage(&conn, llm.clone(), &passage_req(vec![2], false)).is_ok());
        let en_prompt = translate_prompt(AUTO, "en", "natural", &[], "");
        assert!(!en_prompt.contains("rewrite it so it reads"));
    }

    #[test]
    fn a_selected_passage_goes_through_the_graph_with_the_three_tools() {
        let (conn, novel) = book("passage-tools");
        super::super::wiki::set_auto(&conn, novel, true).unwrap();
        let facts = serde_json::json!({ "entries": [
            { "name": "Seol-Hwi", "kind": "character", "translated": "Tuyết Huy" }
        ] });
        let llm = std::sync::Arc::new(Tooly::new(vec![
            calls(vec![call(
                "c1",
                PART_LOOKUP,
                serde_json::json!({ "name": "Seol-Hwi" }),
            )]),
            calls(vec![
                call(
                    "c2",
                    PART_TEXT,
                    serde_json::json!({ "paragraphs": ["Hết."] }),
                ),
                call("c3", PART_FACTS, facts),
            ]),
        ]));
        let p = passage(&conn, llm.clone(), &passage_req(vec![2], false)).unwrap();
        assert_eq!(p.positions, vec![2]);
        assert_eq!(p.paragraphs, vec!["Hết."]);
        assert!(!p.saved);
        // Two tool requests (the lookup, then the text with the facts), no text request.
        let asked = llm.asked.lock().unwrap();
        assert_eq!(asked.len(), 2);
        assert_eq!(*llm.texts.lock().unwrap(), 0);
        let system = asked[0][0]["content"].as_str().unwrap();
        assert!(system.contains("process_content") && system.contains("lookup_wiki"));
        // The lookup was answered, and the facts are in the wiki already.
        assert_eq!(asked[1].last().unwrap()["role"], "tool");
        let wiki = super::super::wiki::entries(&conn, novel).unwrap();
        assert!(wiki.iter().any(|e| e.name == "Seol-Hwi"));
    }
}
