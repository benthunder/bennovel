use super::pdfium_dirs;
use bennovel_book_files::{BookError, OpenCtx};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

/// Opens the file the user picked (a path, or a `content://` URI on Android) and
/// describes where the book reader may put cache files.
pub fn open_picked<R: Runtime>(
    app: &AppHandle<R>,
    path: FilePath,
) -> Result<(std::fs::File, OpenCtx), BookError> {
    let name = path.to_string();
    let local_path = match &path {
        FilePath::Path(p) => Some(p.clone()),
        FilePath::Url(u) => u.to_file_path().ok(),
    };
    let mut opts = OpenOptions::new();
    opts.read(true);
    let file = app.fs().open(path, opts)?;
    let ctx = OpenCtx {
        name,
        path: local_path,
        cache_dir: app
            .path()
            .app_cache_dir()
            .unwrap_or_else(|_| std::env::temp_dir())
            .join("books"),
        pdfium_dirs: pdfium_dirs(app),
    };
    Ok((file, ctx))
}
