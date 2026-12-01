//! Inbound adapter: Tauri commands reading scanned pages with OCR.

use super::FsScannedBooks;
use crate::modules::books::library_commands::open_original;
use crate::shared::{run_ai, user_db, user_db_path};
use bennovel_book_files::BookError;
use bennovel_core::modules::ocr::{OcrService, OcrTask, OCR_WIDTH};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::ocr::SeaOrmOcrRepo;
use tauri::{AppHandle, Runtime};

async fn service<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<OcrService<SeaOrmOcrRepo, FsScannedBooks>, AppError> {
    let path = user_db_path(app, user)?;
    let db = user_db(app, user).await?;
    let (app, db_path) = (app.clone(), path.clone());
    let open = Box::new(move |id| open_original(&app, &db_path, id));
    Ok(OcrService::new(
        SeaOrmOcrRepo::new(db),
        FsScannedBooks::new(path, open),
    ))
}

/// The next chapter with scanned pages to read with OCR, if any.
#[tauri::command]
pub async fn library_ocr_next<R: Runtime>(
    app: AppHandle<R>,
    user: String,
) -> Result<Option<OcrTask>, AppError> {
    let ocr = service(&app, &user).await?;
    // why: the PDF/DjVu readers are blocking.
    run_ai(async move { ocr.next().await }).await
}

/// Page `page` of a library book's kept original, drawn for OCR, as JPEG bytes.
#[tauri::command]
pub async fn library_ocr_page<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    page: u32,
) -> Result<tauri::ipc::Response, AppError> {
    let path = user_db_path(&app, &user)?;
    let render = move || {
        // Opened for each page, so the file is never held open (deleting the book
        // removes it, which Windows refuses for an open file).
        let mut source = open_original(&app, &path, novel_id).ok_or_else(|| {
            AppError::Other(BookError::NoImage(format!("page {page}")).to_string())
        })?;
        let img = source
            .render_page(page, OCR_WIDTH)
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(tauri::ipc::Response::new(img.bytes))
    };
    run_ai(async move { render() }).await
}

/// Stores the text of chapter `index` read with OCR (`pages`: each page's text).
#[tauri::command]
pub async fn library_ocr_save<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    index: usize,
    chapters: usize,
    pages: Vec<String>,
) -> Result<(), AppError> {
    let ocr = service(&app, &user).await?;
    ocr.save(novel_id, index, chapters, &pages).await
}
