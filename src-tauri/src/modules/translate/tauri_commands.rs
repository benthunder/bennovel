//! Inbound adapter: Tauri commands of the translation settings.

use super::settings_service;
use crate::shared::user_db;
use bennovel_core::modules::translate::{AiParallel, Prefs};
use bennovel_core::shared::AppError;
use tauri::{AppHandle, Runtime};

/// The "translation threads" setting (advanced settings in Profile).
#[tauri::command]
pub async fn ai_parallel_get<R: Runtime>(
    app: AppHandle<R>,
    user: String,
) -> Result<AiParallel, AppError> {
    settings_service(user_db(&app, &user).await?)
        .parallel()
        .await
}

/// Saves it, brought into its range; the next chapter translated uses it.
#[tauri::command]
pub async fn ai_parallel_set<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    value: usize,
) -> Result<AiParallel, AppError> {
    settings_service(user_db(&app, &user).await?)
        .set_parallel(value)
        .await
}

/// A book's genre and the user's own instructions for its prompts.
#[tauri::command]
pub async fn ai_prefs_get<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Prefs, AppError> {
    settings_service(user_db(&app, &user).await?)
        .prefs(novel_id)
        .await
}

#[tauri::command]
pub async fn ai_prefs_set<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    prefs: Prefs,
) -> Result<(), AppError> {
    settings_service(user_db(&app, &user).await?)
        .set_prefs(novel_id, &prefs)
        .await
}
