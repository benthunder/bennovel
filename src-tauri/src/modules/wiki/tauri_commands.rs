//! Inbound adapter: Tauri commands of a book's wiki that need no AI.

use crate::shared::user_db;
use bennovel_core::modules::wiki::{BookWiki, WikiService};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::wiki::SeaOrmWikiRepo;
use tauri::{AppHandle, Runtime};

async fn service<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<WikiService<SeaOrmWikiRepo>, AppError> {
    let db = user_db(app, user).await?;
    Ok(WikiService::new(SeaOrmWikiRepo::new(db)))
}

/// A book's wiki: entries, relations and its settings.
#[tauri::command]
pub async fn wiki_get<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<BookWiki, AppError> {
    service(&app, &user).await?.load(novel_id).await
}

/// What the wiki knew by chapter `number` (from 1), for the reader.
#[tauri::command]
pub async fn wiki_at<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    number: i64,
) -> Result<BookWiki, AppError> {
    service(&app, &user)
        .await?
        .at_chapter(novel_id, number)
        .await
}

#[tauri::command]
pub async fn wiki_remove<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uid: String,
) -> Result<(), AppError> {
    service(&app, &user).await?.remove(&uid).await
}

/// Removes the user's selection, all or none; returns how many.
#[tauri::command]
pub async fn wiki_remove_many<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uids: Vec<String>,
) -> Result<usize, AppError> {
    service(&app, &user).await?.remove_many(&uids).await
}

#[tauri::command]
pub async fn wiki_unrelate<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uid: String,
) -> Result<(), AppError> {
    service(&app, &user).await?.remove_relation(&uid).await
}
