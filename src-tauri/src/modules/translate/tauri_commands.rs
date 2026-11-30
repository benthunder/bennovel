//! Inbound adapter: Tauri commands of the translation settings.

use super::{settings_service, translation_service};
use crate::shared::user_db;
use bennovel_core::modules::translate::{AiDraft, AiParallel, Mark, Prefs, Translated, Version};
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

/// The AI text of a chapter, if it was made.
#[tauri::command]
pub async fn ai_chapter<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    index: usize,
    lang: String,
    style: String,
) -> Result<Option<Translated>, AppError> {
    translation_service(user_db(&app, &user).await?)
        .chapter(novel_id, index, &lang, &style)
        .await
}

/// The draft of a chapter being translated: the parts back so far.
#[tauri::command]
pub async fn ai_chapter_draft<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    index: usize,
    lang: String,
    style: String,
) -> Result<Option<AiDraft>, AppError> {
    translation_service(user_db(&app, &user).await?)
        .draft(novel_id, index, &lang, &style)
        .await
}

/// Which chapters have an AI version, and in which languages and styles.
#[tauri::command]
pub async fn ai_marks<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Vec<Mark>, AppError> {
    translation_service(user_db(&app, &user).await?)
        .marks(novel_id)
        .await
}

/// The AI versions of a book (language, style, chapters done).
#[tauri::command]
pub async fn ai_versions<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Vec<Version>, AppError> {
    translation_service(user_db(&app, &user).await?)
        .versions(novel_id)
        .await
}
