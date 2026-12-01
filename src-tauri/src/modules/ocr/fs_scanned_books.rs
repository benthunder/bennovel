use super::BookScanSource;
use crate::modules::books::originals_dir;
use bennovel_book_files::BookSource;
use bennovel_core::modules::ocr::{ScanSource, ScannedBooks};
use std::path::PathBuf;

/// Opens a book's kept original; None when it cannot be read.
pub type OpenOriginal = Box<dyn Fn(i64) -> Option<Box<dyn BookSource>> + Send + Sync>;

/// `ScannedBooks` on disk: the originals kept next to the library file.
pub struct FsScannedBooks {
    db_path: PathBuf,
    open: OpenOriginal,
}

impl FsScannedBooks {
    pub fn new(db_path: PathBuf, open: OpenOriginal) -> Self {
        Self { db_path, open }
    }
}

impl ScannedBooks for FsScannedBooks {
    fn kept(&self) -> Vec<i64> {
        let Ok(entries) = std::fs::read_dir(originals_dir(&self.db_path)) else {
            return Vec::new();
        };
        let mut ids: Vec<i64> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name();
                let (id, _) = name.to_str()?.split_once('.')?;
                id.parse().ok()
            })
            .collect();
        ids.sort();
        ids
    }

    fn open(&self, novel_id: i64) -> Option<Box<dyn ScanSource>> {
        crate::modules::books::original_file(&self.db_path, novel_id)?;
        let source = (self.open)(novel_id)?;
        Some(Box::new(BookScanSource(source)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::ScannedBook;

    #[test]
    fn lists_the_kept_originals_and_opens_only_those() {
        let dir = bennovel_book_files::testing::test_dir()
            .join(format!("scanned-{}", std::process::id()));
        let db_path = dir.join("me.sqlite3");
        let originals = originals_dir(&db_path);
        std::fs::create_dir_all(&originals).unwrap();
        std::fs::write(originals.join("8.djvu"), b"").unwrap();
        std::fs::write(originals.join("7.pdf"), b"").unwrap();
        std::fs::write(originals.join("notes"), b"").unwrap();
        let open: OpenOriginal = Box::new(|_| Some(Box::new(ScannedBook) as Box<dyn BookSource>));
        let books = FsScannedBooks::new(db_path, open);
        assert_eq!(books.kept(), vec![7, 8]);
        assert!(books.open(7).is_some());
        assert!(books.open(9).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
