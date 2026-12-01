//! Learning a chapter into the wiki on its own: the model reads it and calls the
//! wiki's tools, or, when it takes no tools, answers the facts as JSON.

use super::learn_prompts::{json_prompt, learn_prompt};
use crate::ai_kit::steps::AgentStep;
use crate::ai_kit::{Agent, Chat, Flow, Prompt, Tool};
use crate::modules::wiki::tools::{LearnAt, WikiRelateTool, WikiSearchTool, WikiUpsertTool};
use crate::modules::wiki::{ChapterFactsRepo, WikiLearnService, WikiRepo};
use std::sync::Arc;

/// Tool rounds allowed for one chapter.
const MAX_ROUNDS: u8 = 12;

/// Reads `input` (`learn_input`); the tools write the wiki and count `changes`; the
/// model's last words go in `reply`.
pub fn learn_flow<R, F>(
    llm: Arc<dyn Chat>,
    service: Arc<WikiLearnService<R, F>>,
    at: LearnAt,
    genre: &str,
) -> Flow
where
    R: WikiRepo + 'static,
    F: ChapterFactsRepo + 'static,
{
    let prompt = Prompt::new("learn_chapter", learn_prompt(&at.lang, genre), "{{input}}");
    let tools: Vec<Arc<dyn Tool>> = vec![
        Arc::new(WikiSearchTool::new(service.clone(), at.clone())),
        Arc::new(WikiUpsertTool::new(service.clone(), at.clone())),
        Arc::new(WikiRelateTool::new(service, at)),
    ];
    let agent = Agent {
        prompt,
        tools,
        llm,
        max_turns: MAX_ROUNDS,
    };
    Flow {
        name: "learn_chapter",
        steps: vec![Box::new(AgentStep::new("reply", agent))],
    }
}

/// The same reading answered as one JSON object (`reply`), for a model without tools.
pub fn learn_json_flow(llm: Arc<dyn Chat>, lang: &str, genre: &str) -> Flow {
    let agent = Agent {
        prompt: Prompt::new("learn_chapter_json", json_prompt(lang, genre), "{{input}}"),
        tools: vec![],
        llm,
        max_turns: 1,
    };
    Flow {
        name: "learn_chapter_json",
        steps: vec![Box::new(AgentStep::new("reply", agent))],
    }
}
