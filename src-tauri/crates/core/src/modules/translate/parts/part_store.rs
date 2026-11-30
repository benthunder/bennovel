use crate::ai_kit::AiError;

/// Where a chapter's part replies are kept as they come back, and its draft written.
pub trait PartStore: Sync {
    /// The reply kept for the part with `key`.
    fn get(&self, key: &str) -> Result<Option<String>, AiError>;

    /// Keeps a part's reply.
    fn put(&self, key: &str, reply: &str) -> Result<(), AiError>;

    /// Writes a part's paragraphs into the draft at positions `start..`.
    fn place(&self, start: usize, blocks: &[String]) -> Result<(), AiError>;
}
