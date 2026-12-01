use bennovel_core::modules::translate::Live;
use serde::Serialize;

/// `ai-live`: the queue's chapter moved through the flow (None once the worker stops).
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEvent {
    pub user: String,
    pub live: Option<Live>,
}
