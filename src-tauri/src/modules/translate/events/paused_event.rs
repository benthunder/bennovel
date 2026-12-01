use serde::Serialize;

/// `ai-paused`: the LLM can't be used, so the book's chapters wait with the error.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PausedEvent {
    pub user: String,
    pub novel_id: i64,
    pub error: String,
}
