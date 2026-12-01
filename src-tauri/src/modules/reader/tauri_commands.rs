//! Inbound adapter: the reader's commands on a book file opened without importing it.

use super::open_picked;
use bennovel_book_files::{open_source, BookError, BookInfo, OpenBooks, Reopen, Section};
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_fs::FilePath;

/// Opens a book picked by the user without importing it.
/// Only the table of contents is read here (or, for compressed formats, the text is
/// extracted to the cache folder); text is read per section by `book_section`.
#[tauri::command]
pub async fn book_open<R: Runtime>(
    app: AppHandle<R>,
    books: State<'_, OpenBooks>,
    path: FilePath,
) -> Result<BookInfo, BookError> {
    let (file, ctx) = open_picked(&app, path.clone())?;
    let (format, source) = tauri::async_runtime::spawn_blocking(move || open_source(file, &ctx))
        .await
        .map_err(|e| BookError::Parse(e.to_string()))??;
    let reopen: Reopen = Box::new(move || {
        let (file, ctx) = open_picked(&app, path.clone())?;
        open_source(file, &ctx)
    });
    Ok(books.add(format, source, reopen))
}

/// Text of one section. Moves the in-memory window there: neighbours are read
/// ahead in the background and sections far from it are freed.
#[tauri::command]
pub async fn book_section<R: Runtime>(
    app: AppHandle<R>,
    id: u32,
    index: usize,
) -> Result<Section, BookError> {
    let section = tauri::async_runtime::spawn_blocking(move || {
        app.state::<OpenBooks>().get_or_reopen(id)?.section(index)
    })
    .await
    .map_err(|e| BookError::Parse(e.to_string()))??;
    // The cache keeps its own copy; the frontend gets a serialized clone.
    Ok(Section {
        index: section.index,
        paragraphs: section.paragraphs.clone(),
    })
}

/// Closes the file and frees every cached section.
/// It can still be opened again by id (see `OpenBooks::get_or_reopen`).
#[tauri::command]
pub fn book_close(books: State<'_, OpenBooks>, id: u32) {
    books.close(id);
}

/// Serves pictures to the webview through the `bookimg:` scheme, so they load only
/// when shown (`<img loading="lazy">`) and never pass through the IPC as base64.
/// Paths (URL-encoded as a whole by `convertFileSrc`): `{book}/i/{key}` for a
/// picture in the text, `{book}/p/{page}/{width}` for a whole page.
pub fn serve_image<R: Runtime>(app: &AppHandle<R>, path: &str) -> tauri::http::Response<Vec<u8>> {
    let path = bennovel_book_files::image::percent_decode(path.trim_start_matches('/'));
    let result = (|| {
        let mut parts = path.splitn(3, '/');
        let id: u32 = parts
            .next()
            .and_then(|p| p.parse().ok())
            .ok_or(BookError::NotOpen(0))?;
        let book = app.state::<OpenBooks>().get_or_reopen(id)?;
        match (parts.next(), parts.next()) {
            (Some("i"), Some(key)) => book.image(key),
            (Some("p"), Some(rest)) => {
                let (page, width) = rest.split_once('/').unwrap_or((rest, "1200"));
                let page = page.parse().map_err(|_| BookError::NoImage(path.clone()))?;
                book.render_page(page, width.parse().unwrap_or(1200))
            }
            _ => Err(BookError::NoImage(path.clone())),
        }
    })();
    let builder = tauri::http::Response::builder().header("Access-Control-Allow-Origin", "*");
    match result {
        Ok(img) => builder
            .header("Content-Type", img.mime)
            .header("Cache-Control", "max-age=3600")
            .body(img.bytes),
        Err(e) => builder
            .status(404)
            .header("Content-Type", "text/plain")
            .body(e.to_string().into_bytes()),
    }
    .unwrap_or_default()
}
