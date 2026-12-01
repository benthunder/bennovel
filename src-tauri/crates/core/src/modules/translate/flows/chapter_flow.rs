use super::prompts::{book_rules, title_prompt, translate_prompt};
use super::ChapterState;
use crate::ai_kit::steps::StateStep;
use crate::ai_kit::{Chat, Flow, Step, StepOutcome};
use crate::modules::translate::langs::AUTO;
use crate::modules::translate::parts::{run_parts, PartRun, PartTools, SystemPrompt};
use crate::modules::translate::reply_text::clean;
use crate::modules::translate::{
    BookMemory, ChapterHooks, Mode, PartCacheRepo, RepoPartStore, SavedText, Stage, TranslationRepo,
};
use crate::modules::wiki::WIKI_LANG;
use crate::shared::{replace_words, word_count, AppError};
use std::sync::Arc;

/// Where the chapter's state is kept in the flow's vars.
pub const STATE: &str = "state";

/// The ports and settings a chapter's steps work with.
pub struct ChapterDeps<T, P, M> {
    pub texts: Arc<T>,
    pub parts: Arc<P>,
    pub memory: Arc<M>,
    pub llm: Arc<dyn Chat>,
    pub hooks: ChapterHooks,
}

impl<T, P, M> Clone for ChapterDeps<T, P, M> {
    fn clone(&self) -> Self {
        Self {
            texts: self.texts.clone(),
            parts: self.parts.clone(),
            memory: self.memory.clone(),
            llm: self.llm.clone(),
            hooks: self.hooks.clone(),
        }
    }
}

/// A chapter's steps: detect → recall → translate → save → learn.
pub fn chapter_flow<T, P, M>(deps: ChapterDeps<T, P, M>) -> Flow
where
    T: TranslationRepo + 'static,
    P: PartCacheRepo + 'static,
    M: BookMemory + 'static,
{
    let d = deps.clone();
    let detect = StateStep::new("detect", STATE, move |mut s: ChapterState| {
        d.hooks.enter(Stage::Detect);
        // The model finds the book's language from the text itself, and translates, or
        // rewrites a text already in the target language, in one request.
        s.mode = Some(Mode::Translate);
        Ok((s, StepOutcome::Next))
    });
    let d = deps.clone();
    let recall = StateStep::new("recall", STATE, move |mut s: ChapterState| {
        d.hooks.enter(Stage::Recall);
        let text = s.paragraphs.join("\n\n");
        s.notes = d
            .memory
            .recall(&s.at(), &text, &s.genre, &s.terms, Some(d.llm.as_ref()))?;
        Ok((s, StepOutcome::Next))
    });
    let d = deps.clone();
    let translate = StateStep::new_async("translate", STATE, move |s: ChapterState| {
        let d = d.clone();
        async move {
            d.hooks.enter(Stage::Translate);
            Ok((write(s, &d).await?, StepOutcome::Next))
        }
    });
    let d = deps.clone();
    let save = StateStep::new_async("save", STATE, move |s: ChapterState| {
        let d = d.clone();
        async move {
            d.hooks.enter(Stage::Save);
            let text = SavedText {
                at: s.version(),
                title: s.out_title.clone(),
                paragraphs: s.out.clone(),
                word_count: word_count(&s.out.join("\n\n")),
                model: d.llm.model().to_string(),
            };
            d.texts.save(&text).await?;
            d.parts.clear_parts(&s.version()).await?;
            d.memory.keep_found(&s.at(), &s.found)?;
            Ok((s, StepOutcome::Next))
        }
    });
    let d = deps;
    let learn = StateStep::new("learn", STATE, move |s: ChapterState| {
        if d.hooks.learn_found_later && d.memory.has_facts(&s.found) {
            return Ok((s, StepOutcome::Done));
        }
        let (source, translated) = (s.paragraphs.join("\n\n"), s.out.join("\n\n"));
        if d.hooks.learn_in_background {
            let (memory, llm, at, found) =
                (d.memory.clone(), d.llm.clone(), s.at(), s.found.clone());
            std::thread::spawn(move || {
                if let Err(e) = memory.learn(&at, llm, &source, &translated, &found) {
                    eprintln!("wiki learn: {e}");
                }
            });
            return Ok((s, StepOutcome::Done));
        }
        d.hooks.enter(Stage::Learn);
        d.memory
            .learn(&s.at(), d.llm.clone(), &source, &translated, &s.found)?;
        Ok((s, StepOutcome::Done))
    });
    let steps: Vec<Box<dyn Step>> = vec![
        Box::new(detect),
        Box::new(recall),
        Box::new(translate),
        Box::new(save),
        Box::new(learn),
    ];
    Flow {
        name: "translate_chapter",
        steps,
    }
}

/// The chapter's parts through the LLM, each kept (and placed in its draft) as it
/// comes back.
async fn write<T, P, M>(
    mut s: ChapterState,
    d: &ChapterDeps<T, P, M>,
) -> Result<ChapterState, AppError>
where
    T: TranslationRepo + 'static,
    P: PartCacheRepo + 'static,
    M: BookMemory + 'static,
{
    let base = translate_prompt(AUTO, &s.req.lang, &s.req.style, &s.terms, "")
        + &book_rules(&s.genre, &s.req.lang, &s.instructions);
    let (memory, at, notes) = (d.memory.clone(), s.at(), s.notes.clone());
    let system: SystemPrompt =
        Arc::new(move |part: &str| format!("{base}{}", memory.hints(&at, &notes, part, true)));
    let title = (!s.title.trim().is_empty()).then(|| (title_prompt(&s.req.lang), s.title.clone()));
    let run = PartRun {
        system,
        extract: d.memory.facts_prompt(&s.genre),
        tools: Some(Arc::new(part_tools(&s, d))),
        title,
        progress: d.hooks.progress.clone(),
        stop: d.hooks.stop.clone(),
        parallel: s.parallel,
    };
    let store = RepoPartStore::new(
        d.texts.as_ref(),
        d.parts.as_ref(),
        s.version(),
        &s.title,
        &s.paragraphs,
    );
    let (out, title, found) = run_parts(d.llm.clone(), &s.paragraphs, &run, Some(&store)).await?;
    s.out = out;
    s.found = found;
    s.out_title = title
        .map(|t| clean(&t).lines().next().unwrap_or_default().to_string())
        .unwrap_or_default();
    settle_names(&mut s, d.memory.as_ref());
    Ok(s)
}

/// The tools each part is offered: look a name up, keep the part's facts.
fn part_tools<T, P, M: BookMemory + 'static>(
    s: &ChapterState,
    d: &ChapterDeps<T, P, M>,
) -> PartTools {
    let (memory, at, llm) = (d.memory.clone(), s.at(), d.llm.clone());
    let lookup = Arc::new(move |name: &str| memory.lookup(&at, llm.as_ref(), name));
    let (memory, at) = (d.memory.clone(), s.at());
    let keep = Arc::new(move |facts: &str| memory.keep_part(&at, facts));
    PartTools::new(&s.genre, lookup, keep)
}

/// The names the parts wrote differently from the wiki written the wiki's way. Only
/// for a translation in the wiki's language.
fn settle_names<M: BookMemory>(s: &mut ChapterState, memory: &M) {
    if s.req.lang != WIKI_LANG || s.found.is_empty() {
        return;
    }
    let pairs = match memory.settled_names(&s.at(), &s.found) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("ai settle names: {e}");
            return;
        }
    };
    let swap = |text: &str, from: &str, to: &str| match from.is_empty() {
        true => text.to_string(),
        false => replace_words(text, from, to).unwrap_or_else(|| text.to_string()),
    };
    for (from, to) in &pairs {
        for p in s.out.iter_mut() {
            *p = swap(p, from, to);
        }
        s.out_title = swap(&s.out_title, from, to);
    }
}
