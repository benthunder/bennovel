//! Inbound adapter: backup and restore through files the user picks.

use super::SqliteLibraryArchive;
use crate::shared::user_db_path;
use bennovel_core::modules::backup::BackupService;
use bennovel_core::shared::AppError;
use tauri::{AppHandle, Runtime};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

fn service<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<BackupService<SqliteLibraryArchive>, AppError> {
    Ok(BackupService::new(SqliteLibraryArchive::new(user_db_path(
        app, user,
    )?)))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

fn open<R: Runtime>(
    app: &AppHandle<R>,
    path: FilePath,
    write: bool,
) -> Result<std::fs::File, AppError> {
    let mut opts = OpenOptions::new();
    if write {
        opts.write(true).create(true).truncate(true);
    } else {
        opts.read(true);
    }
    app.fs()
        .open(path, opts)
        .map_err(|e| AppError::Other(e.to_string()))
}

/// Writes a backup of the library to `path` (picked in the save dialog): books with
/// their AI translations, history, favourites, replace rules, glossaries, downloaded
/// novels, the LLM settings (API key included) and the app's `settings` (JSON).
/// Returns its size in bytes.
#[tauri::command]
pub async fn library_backup<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    path: FilePath,
    settings: Option<String>,
) -> Result<u64, AppError> {
    let service = service(&app, &user)?;
    blocking(move || {
        let mut out = open(&app, path, true)?;
        let size = service.backup(settings.as_deref(), &mut out)?;
        out.sync_all().map_err(|e| AppError::Other(e.to_string()))?;
        Ok(size)
    })
    .await
}

/// Brings back a backup picked by the user; returns the app's settings it kept (JSON).
#[tauri::command]
pub async fn library_restore<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    path: FilePath,
) -> Result<Option<String>, AppError> {
    let service = service(&app, &user)?;
    blocking(move || service.restore(&mut open(&app, path, false)?)).await
}
