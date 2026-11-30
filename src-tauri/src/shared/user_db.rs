//! Helpers for inbound Tauri adapters only: the core never sees an `AppHandle`.

use super::{connect, library_file, AppError};
use sea_orm::DatabaseConnection;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime};

pub fn user_db_path<R: Runtime>(app: &AppHandle<R>, user: &str) -> Result<PathBuf, AppError> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(library_file(&dir, user))
}

pub async fn user_db<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<DatabaseConnection, AppError> {
    connect(&user_db_path(app, user)?).await
}
