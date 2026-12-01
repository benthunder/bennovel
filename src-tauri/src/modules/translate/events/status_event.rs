use super::super::background_notice;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};

/// `ai-status`: a chapter translated from the reader moved, so the pipeline panel
/// reads `ai_status` again.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusEvent {
    user: String,
}

impl StatusEvent {
    pub fn send<R: Runtime>(app: &AppHandle<R>, user: &str) {
        background_notice::changed();
        let _ = app.emit("ai-status", Self { user: user.into() });
    }
}
