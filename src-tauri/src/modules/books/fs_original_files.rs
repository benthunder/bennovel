use bennovel_core::modules::books::OriginalFiles;
use std::path::PathBuf;

/// `OriginalFiles` on disk, next to the library file (`originals_dir`).
pub struct FsOriginalFiles {
    db_path: PathBuf,
}

impl FsOriginalFiles {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

impl OriginalFiles for FsOriginalFiles {
    fn remove(&self, novel_id: i64) {
        if let Some(file) = crate::modules::books::original_file(&self.db_path, novel_id) {
            // why: a missing or locked original must not stop the book's removal.
            let _ = std::fs::remove_file(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_the_kept_original_only() {
        let dir = bennovel_book_files::testing::test_dir()
            .join(format!("originals-{}", std::process::id()));
        let db_path = dir.join("me.sqlite3");
        let originals = crate::modules::books::originals_dir(&db_path);
        std::fs::create_dir_all(&originals).unwrap();
        std::fs::write(originals.join("7.pdf"), b"x").unwrap();
        std::fs::write(originals.join("8.pdf"), b"x").unwrap();
        let files = FsOriginalFiles::new(db_path);
        files.remove(7);
        files.remove(99);
        assert!(!originals.join("7.pdf").exists());
        assert!(originals.join("8.pdf").exists());
    }
}
