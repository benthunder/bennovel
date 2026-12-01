//! Inbound adapter: Tauri commands that import library books and open them in the reader.

use super::tauri_commands::books_service;
use super::{add_chapter_file, folder_files, import_file, import_files, library_picture};
use super::{open_original, DbBook};
use super::{FsOriginalFiles, ImportProgress, LibraryDetail, OpenedLibraryBook};
use crate::modules::reader::open_picked;
use bennovel_book_files::{open_source, BookError, BookSource, OpenBooks, Reopen};
use bennovel_core::modules::books::{ChapterNo, LastRead, LibraryBook, COVER_KEY};
use bennovel_core::shared::AppError;
use std::path::PathBuf;
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_fs::FilePath;

/// The user's library file (see `shared::library_file`).
fn db_path<R: Runtime>(app: &AppHandle<R>, user: &str) -> Result<PathBuf, BookError> {
    crate::shared::user_db_path(app, user).map_err(|e| BookError::Parse(e.to_string()))
}

/// Serves a library book's cover through the `bookimg:` scheme, at
/// `cover/{novel_id}/{user}` (the user part URL-encoded, empty for a guest).
pub fn serve_cover<R: Runtime>(app: &AppHandle<R>, path: &str) -> tauri::http::Response<Vec<u8>> {
    let path = bennovel_book_files::image::percent_decode(path.trim_start_matches('/'));
    let result = (|| {
        let rest = path.strip_prefix("cover/").unwrap_or_default();
        let (id, user) = rest.split_once('/').unwrap_or((rest, ""));
        let id: i64 = id.parse().map_err(|_| BookError::NoImage(path.clone()))?;
        let library = db_path(app, user)?;
        // A user without a library has no cover; the file is not made here.
        if !library.is_file() {
            return Err(BookError::NoImage(path.clone()));
        }
        library_picture(&library, id, COVER_KEY)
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

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, BookError> + Send + 'static,
) -> Result<T, BookError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| BookError::Parse(e.to_string()))?
}

/// A library book as listed, through the books service.
async fn listed<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
    novel_id: i64,
) -> Result<LibraryBook, BookError> {
    Ok(books_service(app, user).await?.find(novel_id).await?)
}

/// Imports a picked file into the library. Sections are read and stored one by one;
/// a `library-import` event reports each stored chapter.
#[tauri::command]
pub async fn library_import<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    path: FilePath,
) -> Result<LibraryBook, BookError> {
    let db_file = db_path(&app, &user)?;
    let (file, ctx) = open_picked(&app, path)?;
    let progress = ImportProgress::emitter(&app, &ctx.name);
    let id = blocking(move || {
        let files = FsOriginalFiles::new(db_file.clone());
        let (file, ctx, staged) = files.stage(file, ctx)?;
        let (format, source) = open_source(file, &ctx)?;
        Ok(import_file(
            &db_file, format, source, staged, &ctx.name, progress,
        )?)
    })
    .await?;
    listed(&app, &user, id).await
}

/// Adds a picked file to a library book as one chapter numbered `number` ("12", "1.2"),
/// placed after the chapters numbered below it; `title` falls back to the file's own.
#[tauri::command]
pub async fn library_add_chapter<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    number: String,
    title: Option<String>,
    path: FilePath,
) -> Result<LibraryBook, BookError> {
    let number =
        ChapterNo::parse(&number).ok_or_else(|| AppError::Invalid("chapter-number-bad".into()))?;
    let db_file = db_path(&app, &user)?;
    let (file, ctx) = open_picked(&app, path)?;
    blocking(move || {
        let (_, source) = open_source(file, &ctx)?;
        Ok(add_chapter_file(&db_file, novel_id, number, title, source)?)
    })
    .await?;
    listed(&app, &user, novel_id).await
}

/// Imports a folder of chapter files as one book, a file per chapter, ordered by the
/// chapter numbers in their names (`FolderBook`). `paths` is either the picked folder
/// (desktop; its subfolders are read too) or the picked files (Android, which has
/// no folder picker).
#[tauri::command]
pub async fn library_import_folder<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    paths: Vec<FilePath>,
) -> Result<LibraryBook, BookError> {
    let db_file = db_path(&app, &user)?;
    let app2 = app.clone();
    let id = blocking(move || {
        let (title, files) = folder_files(paths)?;
        let named = files.into_iter().map(|f| (f.to_string(), f)).collect();
        import_files(&app2, &db_file, title, named)
    })
    .await?;
    listed(&app, &user, id).await
}

/// Android: picks a folder in the system picker, walks it and its subfolders (each
/// folder is listed through the document tree, see `plugins/folder-picker`) and
/// imports its book files as one book. Resolves to None when the picker is cancelled.
#[tauri::command]
pub async fn library_import_android_folder<R: Runtime>(
    app: AppHandle<R>,
    user: String,
) -> Result<Option<LibraryBook>, BookError> {
    #[cfg(target_os = "android")]
    {
        let db_file = db_path(&app, &user)?;
        let app2 = app.clone();
        let id = blocking(move || super::import_picked_tree(&app2, &db_file)).await?;
        match id {
            Some(id) => listed(&app, &user, id).await.map(Some),
            None => Ok(None),
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, user);
        Err(BookError::NotYet(
            "Folder picking through the document tree",
        ))
    }
}

/// Opens a library book in the reader, at the place it was left.
#[tauri::command]
pub async fn library_open<R: Runtime>(
    app: AppHandle<R>,
    books: State<'_, OpenBooks>,
    user: String,
    novel_id: i64,
) -> Result<OpenedLibraryBook, BookError> {
    let path = db_path(&app, &user)?;
    let reopen: Reopen = {
        let (app, path) = (app.clone(), path.clone());
        Box::new(move || {
            let original = open_original(&app, &path, novel_id);
            let (format, source) = DbBook::open(&path, novel_id, original)?;
            Ok((format, Box::new(source) as Box<dyn BookSource>))
        })
    };
    let app2 = app.clone();
    let (format, source) = blocking(move || {
        let original = open_original(&app2, &path, novel_id);
        DbBook::open(&path, novel_id, original)
    })
    .await?;
    let saved = books_service(&app, &user).await?.get(novel_id).await?;
    let lang = saved.as_ref().map_or_else(String::new, |b| b.lang.clone());
    let last = saved.and_then(|b| b.last_read);
    let book = books.add(format, Box::new(source), reopen);
    let (index, progress) = LastRead::resume_in(last.as_ref(), book.sections.len());
    Ok(OpenedLibraryBook {
        book,
        novel_id,
        lang,
        index,
        progress,
    })
}

#[tauri::command]
pub async fn library_detail<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<LibraryDetail, BookError> {
    let path = db_path(&app, &user)?;
    let app2 = app.clone();
    let sections = blocking(move || {
        // The original gives PDF chapters their page ranges, as in the reader.
        let original = open_original(&app2, &path, novel_id);
        let (_, source) = DbBook::open(&path, novel_id, original)?;
        Ok(source.sections())
    })
    .await?;
    let book = listed(&app, &user, novel_id).await?;
    Ok(LibraryDetail { book, sections })
}
