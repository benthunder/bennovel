use serde::Serialize;

/// `ai-stopped`: the user paused or stopped a chapter half way.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoppedEvent {
    pub user: String,
    pub novel_id: i64,
}
