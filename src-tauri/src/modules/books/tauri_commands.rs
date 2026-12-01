//! Inbound adapter: Tauri commands of the library list and book details.

use super::FsOriginalFiles;
use crate::shared::{user_db, user_db_path};
use bennovel_core::modules::books::{BookEdit, BooksService, LibraryBook};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::books::SeaOrmBooksRepo;
use tauri::{AppHandle, Runtime};

pub type AppBooksService = BooksService<SeaOrmBooksRepo, FsOriginalFiles>;

/// The books service on `user`'s library (also used by the legacy import and reader).
pub async fn books_service<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<AppBooksService, AppError> {
    let files = FsOriginalFiles::new(user_db_path(app, user)?);
    let repo = SeaOrmBooksRepo::new(user_db(app, user).await?);
    Ok(BooksService::new(repo, files))
}

#[tauri::command]
pub async fn library_list<R: Runtime>(
    app: AppHandle<R>,
    user: String,
) -> Result<Vec<LibraryBook>, AppError> {
    books_service(&app, &user).await?.list().await
}

#[tauri::command]
pub async fn library_save_progress<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    index: usize,
    progress: f64,
) -> Result<(), AppError> {
    books_service(&app, &user)
        .await?
        .save_progress(novel_id, index, progress)
        .await
}

/// Saves a book's title, author and description; returns the book as listed.
#[tauri::command]
pub async fn library_update<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    title: String,
    author: String,
    description: String,
) -> Result<LibraryBook, AppError> {
    let edit = BookEdit::from_input(&title, &author, &description);
    books_service(&app, &user)
        .await?
        .update(novel_id, edit)
        .await
}

#[tauri::command]
pub async fn library_delete<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<(), AppError> {
    books_service(&app, &user).await?.delete(novel_id).await
}
