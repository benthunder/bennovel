//! Where kept PDF/DjVu originals live: a folder next to the library file, one file
//! per book named by its id (`{novel_id}.pdf`).

use std::path::{Path, PathBuf};

/// Extensions of the originals kept next to the library.
pub const ORIGINAL_EXTS: [&str; 2] = ["pdf", "djvu"];

/// Folder next to the library file holding kept originals.
pub fn originals_dir(db_path: &Path) -> PathBuf {
    db_path.with_extension("files")
}

/// The kept original of a book in the originals folder `dir`, if there is one.
pub fn original_in(dir: &Path, novel_id: i64) -> Option<PathBuf> {
    ORIGINAL_EXTS
        .iter()
        .map(|ext| dir.join(format!("{novel_id}.{ext}")))
        .find(|p| p.is_file())
}

/// The kept original of a book, if there is one.
pub fn original_file(db_path: &Path, novel_id: i64) -> Option<PathBuf> {
    original_in(&originals_dir(db_path), novel_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_kept_pdf_or_djvu_next_to_the_library() {
        let dir = bennovel_book_files::testing::test_dir()
            .join(format!("original-paths-{}", std::process::id()));
        let db_path = dir.join("me.sqlite3");
        let originals = originals_dir(&db_path);
        std::fs::create_dir_all(&originals).unwrap();
        std::fs::write(originals.join("3.djvu"), b"x").unwrap();
        assert_eq!(original_file(&db_path, 3), Some(originals.join("3.djvu")));
        assert_eq!(original_file(&db_path, 4), None);
    }
}
