use super::prompts::{book_rules, context_prompt, translate_prompt};
use super::{PassageState, STATE};
use crate::ai_kit::steps::StateStep;
use crate::ai_kit::{Chat, Flow, Step, StepOutcome};
use crate::modules::translate::langs::AUTO;
use crate::modules::translate::parts::{answer_part, PartTools};
use crate::modules::translate::reply_text::{clean, fit, reply_paragraphs, split_reply};
use crate::modules::translate::{BookMemory, TranslationRepo};
use crate::shared::AppError;
use std::sync::Arc;

/// A passage's steps: recall → translate → save.
pub fn passage_flow<T, M>(texts: Arc<T>, memory: Arc<M>, llm: Arc<dyn Chat>) -> Flow
where
    T: TranslationRepo + 'static,
    M: BookMemory + 'static,
{
    let m = memory.clone();
    let recall = StateStep::new("recall", STATE, move |mut s: PassageState| {
        let text = s.paras.join("\n\n");
        s.notes = m.recall(&s.at(), &text, &s.genre, &s.terms, None)?;
        Ok((s, StepOutcome::Next))
    });
    let translate = StateStep::new("translate", STATE, move |s: PassageState| {
        Ok((write(s, memory.clone(), llm.clone())?, StepOutcome::Next))
    });
    let save = StateStep::new_async("save", STATE, move |mut s: PassageState| {
        let texts = texts.clone();
        async move {
            let blocks: Vec<(i64, String)> = s
                .positions
                .iter()
                .copied()
                .zip(s.out.iter().cloned())
                .collect();
            s.saved = texts.patch_published(&s.version(), &blocks).await?;
            Ok((s, StepOutcome::Done))
        }
    });
    let steps: Vec<Box<dyn Step>> = vec![Box::new(recall), Box::new(translate), Box::new(save)];
    Flow {
        name: "translate_passage",
        steps,
    }
}

/// One request with the tools, else as text (the facts after `WIKI_MARK`); a reply that
/// talks to the user is asked once more.
fn write<M: BookMemory + 'static>(
    mut s: PassageState,
    memory: Arc<M>,
    llm: Arc<dyn Chat>,
) -> Result<PassageState, AppError> {
    let base = translate_prompt(AUTO, &s.req.lang, &s.req.style, &s.terms, "")
        + &book_rules(&s.genre, &s.req.lang, &s.instructions);
    let at = s.at();
    let prompt = |part: &str| {
        let mut p = format!("{base}{}", memory.hints(&at, &s.notes, part, false));
        if let Some(c) = &s.before {
            p.push_str(&context_prompt(c));
        }
        p
    };
    let (m1, a1, model) = (memory.clone(), at.clone(), llm.clone());
    let (m2, a2) = (memory.clone(), at.clone());
    let tools = PartTools::new(
        &s.genre,
        Arc::new(move |q: &str| m1.lookup(&a1, model.as_ref(), q)),
        Arc::new(move |facts: &str| m2.keep_part(&a2, facts)),
    );
    let extract = memory.facts_prompt(&s.genre);
    let paras: Vec<&str> = s.paras.iter().map(String::as_str).collect();
    let reply = answer_part(llm.as_ref(), &prompt, &extract, &paras, Some(&tools))?;
    let body = clean(split_reply(&reply).0);
    s.out = fit(reply_paragraphs(&body, paras.len()), paras.len());
    Ok(s)
}
