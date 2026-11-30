//! Inbound adapter: Tauri commands of the user's global wiki.

use crate::shared::user_db;
use bennovel_core::modules::global_wiki::{GlobalEntry, GlobalInput, GlobalWikiService};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::global_wiki::SeaOrmGlobalWikiRepo;
use tauri::{AppHandle, Runtime};

async fn service<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<GlobalWikiService<SeaOrmGlobalWikiRepo>, AppError> {
    let db = user_db(app, user).await?;
    Ok(GlobalWikiService::new(SeaOrmGlobalWikiRepo::new(db)))
}

#[tauri::command]
pub async fn global_wiki_list<R: Runtime>(
    app: AppHandle<R>,
    user: String,
) -> Result<Vec<GlobalEntry>, AppError> {
    service(&app, &user).await?.list().await
}

#[tauri::command]
pub async fn global_wiki_save<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    entry: GlobalInput,
) -> Result<GlobalEntry, AppError> {
    service(&app, &user).await?.save(entry).await
}

#[tauri::command]
pub async fn global_wiki_remove<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uid: String,
) -> Result<(), AppError> {
    service(&app, &user).await?.remove(&uid).await
}
