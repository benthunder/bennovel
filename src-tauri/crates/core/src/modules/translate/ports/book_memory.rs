use super::super::MemoryAt;
use crate::ai_kit::Chat;
use crate::shared::AppError;
use serde_json::Value;
use std::sync::Arc;

/// Outbound port: what the book already knows (its wiki, cast, the genre's shared terms,
/// the user's global wiki), put in a text's prompts and fed with what the text brings.
// why: sync, as the LLM it may call and the stores behind it (vector search) block.
pub trait BookMemory: Send + Sync {
    /// What `text` names, gathered once before its parts are sent: kept in the flow's
    /// state as it is and handed back to `hints`. `llm` helps find the names, when given;
    /// shared terms the glossary already has are left out.
    fn recall(
        &self,
        at: &MemoryAt,
        text: &str,
        genre: &str,
        glossary: &[(String, String)],
        llm: Option<&dyn Chat>,
    ) -> Result<Value, AppError>;

    /// What a part's prompt adds from `notes`; `fresh` looks the wiki up again first, for
    /// the names the parts before it put in.
    fn hints(&self, at: &MemoryAt, notes: &Value, part: &str, fresh: bool) -> String;

    /// What a part asked as text adds to its prompt so its reply also brings the facts.
    fn facts_prompt(&self, genre: &str) -> String;

    /// The answer to `lookup_wiki` for `name`.
    fn lookup(&self, at: &MemoryAt, llm: &dyn Chat, name: &str) -> String;

    /// Puts a part's facts in the wiki right away; a failure is only logged.
    fn keep_part(&self, at: &MemoryAt, facts: &str);

    /// Whether any of the facts the parts brought reads as facts.
    fn has_facts(&self, found: &[String]) -> bool;

    /// (as written, as the wiki keeps it) for the names the parts wrote their own way.
    fn settled_names(
        &self,
        at: &MemoryAt,
        found: &[String],
    ) -> Result<Vec<(String, String)>, AppError>;

    /// Keeps the facts and the cast a saved chapter's parts brought.
    fn keep_found(&self, at: &MemoryAt, found: &[String]) -> Result<(), AppError>;

    /// Learns the chapter into the book's wiki.
    fn learn(
        &self,
        at: &MemoryAt,
        llm: Arc<dyn Chat>,
        source: &str,
        translated: &str,
        found: &[String],
    ) -> Result<(), AppError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeBookMemory;

    fn assert_port<T: BookMemory>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeBookMemory::default());
    }
}
