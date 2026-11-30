use crate::modules::wiki::flows::learn_prompts::{part_tools, tool_prompt};
use crate::modules::wiki::WIKI_LANG;
use serde_json::Value;
use std::sync::atomic::AtomicBool;

/// The tools a translation or rewrite offers each part: write the text, record wiki
/// facts, look a name up.
pub struct PartTools<'a> {
    pub defs: Value,
    /// Added to the part's prompt: how to answer through the tools, the wiki's rules.
    pub note: String,
    /// The answer to `lookup_wiki` for a name.
    pub lookup: &'a (dyn Fn(&str) -> String + Sync),
    /// Puts a part's wiki facts in the wiki as soon as they come (`process_wiki`).
    pub keep: &'a (dyn Fn(&str) + Sync),
    /// The API or model refused tools: the remaining parts are asked as text.
    pub off: AtomicBool,
}

impl<'a> PartTools<'a> {
    /// The tools for a book of `genre`; the wiki is kept in Vietnamese whatever the
    /// translation's language.
    pub fn new(
        genre: &str,
        lookup: &'a (dyn Fn(&str) -> String + Sync),
        keep: &'a (dyn Fn(&str) + Sync),
    ) -> Self {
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
        let lookup = |_: &str| String::new();
        let keep = |_: &str| {};
        let tools = PartTools::new("", &lookup, &keep);
        assert_eq!(tools.defs.as_array().unwrap().len(), 3);
        assert!(!tools.off.load(Ordering::SeqCst) && !tools.note.is_empty());
    }
}
