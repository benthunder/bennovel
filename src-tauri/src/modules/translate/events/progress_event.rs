use bennovel_core::modules::translate::QueueProgress;
use serde::Serialize;

/// `ai-progress`: a request's counts after each chapter.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub user: String,
    #[serde(flatten)]
    pub progress: QueueProgress,
}
