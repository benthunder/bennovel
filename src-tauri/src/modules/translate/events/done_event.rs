use bennovel_core::modules::translate::QueueProgress;
use serde::Serialize;

/// `ai-done`: the last chapter of a request is through.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoneEvent {
    pub user: String,
    pub title: String,
    #[serde(flatten)]
    pub progress: QueueProgress,
}
