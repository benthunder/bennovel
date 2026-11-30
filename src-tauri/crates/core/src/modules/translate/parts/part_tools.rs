use crate::modules::wiki::flows::learn_prompts::{part_tools, tool_prompt};
use crate::modules::wiki::WIKI_LANG;
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// The answer to `lookup_wiki` for a name.
pub type Lookup = Arc<dyn Fn(&str) -> String + Send + Sync>;
/// Puts a part's wiki facts in the wiki.
pub type Keep = Arc<dyn Fn(&str) + Send + Sync>;

/// The tools a translation or rewrite offers each part: write the text, record wiki
/// facts, look a name up.
pub struct PartTools {
    pub defs: Value,
    /// Added to the part's prompt: how to answer through the tools, the wiki's rules.
    pub note: String,
    /// The answer to `lookup_wiki` for a name.
    pub lookup: Lookup,
    /// Puts a part's wiki facts in the wiki as soon as they come (`process_wiki`).
    pub keep: Keep,
    /// The API or model refused tools: the remaining parts are asked as text.
    pub off: AtomicBool,
}

impl PartTools {
    /// The tools for a book of `genre`; the wiki is kept in Vietnamese whatever the
    /// translation's language.
    pub fn new(genre: &str, lookup: Lookup, keep: Keep) -> Self {
        Self {
            defs: part_tools(WIKI_LANG),
            note: tool_prompt(WIKI_LANG, genre),
            lookup,
            keep,
            off: AtomicBool::new(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn starts_on_with_the_three_tools() {
        let tools = PartTools::new("", Arc::new(|_| String::new()), Arc::new(|_| {}));
        assert_eq!(tools.defs.as_array().unwrap().len(), 3);
        assert!(!tools.off.load(Ordering::SeqCst) && !tools.note.is_empty());
    }
}
