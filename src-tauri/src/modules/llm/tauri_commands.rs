//! Inbound adapter: Tauri commands of the user's own LLM.

use super::llm_service;
use crate::shared::{run_ai, user_db};
use bennovel_core::modules::llm::{LlmConfig, LlmSettings};
use bennovel_core::shared::AppError;
use tauri::{AppHandle, Runtime};

/// The LLM set for this library, without its key.
#[tauri::command]
pub async fn llm_config_get<R: Runtime>(
    app: AppHandle<R>,
    user: String,
) -> Result<Option<LlmSettings>, AppError> {
    llm_service(user_db(&app, &user).await?).settings().await
}

/// Saves the LLM after checking it answers (an empty key keeps the saved one); None
/// forgets it. Kept in the library file, never synced.
#[tauri::command]
pub async fn llm_config_set<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    config: Option<LlmConfig>,
) -> Result<(), AppError> {
    let db = user_db(&app, &user).await?;
    run_ai(async move { llm_service(db).set(config).await }).await
}
