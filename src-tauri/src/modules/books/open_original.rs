use super::original_file;
use crate::modules::reader::pdfium_dirs;
use bennovel_book_files::{open_source, BookSource, OpenCtx};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

/// Opens the kept original of a library book (for page pictures), if any.
pub fn open_original<R: Runtime>(
    app: &AppHandle<R>,
    db_file: &Path,
    novel_id: i64,
) -> Option<Box<dyn BookSource>> {
    let cache_dir = app.path().app_cache_dir().ok()?.join("books");
    open_kept(db_file, novel_id, cache_dir, pdfium_dirs(app))
}

fn open_kept(
    db_file: &Path,
    novel_id: i64,
    cache_dir: PathBuf,
    pdfium_dirs: Vec<PathBuf>,
) -> Option<Box<dyn BookSource>> {
    let file = original_file(db_file, novel_id)?;
    let ctx = OpenCtx {
        name: file.display().to_string(),
        path: Some(file.clone()),
        cache_dir,
        pdfium_dirs,
    };
    // Without Pdfium the book still opens, as text only.
    open_source(std::fs::File::open(&file).ok()?, &ctx)
        .ok()
        .map(|(_, source)| source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_without_a_kept_original_has_none() {
        let dir = bennovel_book_files::testing::test_dir();
        let db = dir.join("no-original.sqlite3");
        assert!(open_kept(&db, 1, dir, vec![]).is_none());
    }
}
