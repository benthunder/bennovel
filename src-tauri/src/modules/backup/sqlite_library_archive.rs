use crate::library::db;
use crate::library::sync::{self, SyncError};
use crate::modules::books::originals_dir;
use bennovel_core::modules::backup::LibraryArchive;
use bennovel_core::shared::AppError;
use std::io::{Read, Write};
use std::path::PathBuf;

/// `LibraryArchive` on the library file: a gzipped SQLite copy (legacy `sync.rs`).
// why: VACUUM INTO, ATTACH and the backup API are SQLite file operations SeaORM can't express.
pub struct SqliteLibraryArchive {
    db_path: PathBuf,
}

impl SqliteLibraryArchive {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

fn app_error(e: SyncError) -> AppError {
    match e {
        SyncError::Db(e) => AppError::Db(e.to_string()),
        SyncError::Io(e) => AppError::Other(e.to_string()),
        // The app looks for this word to ask for an update.
        SyncError::Outdated => AppError::Invalid("sync-outdated".into()),
    }
}

fn io_error(e: std::io::Error) -> AppError {
    AppError::Other(e.to_string())
}

impl LibraryArchive for SqliteLibraryArchive {
    fn pack(&self, settings: Option<&str>, out: &mut dyn Write) -> Result<u64, AppError> {
        let gz = self.db_path.with_extension("backup.gz");
        let result = (|| {
            let conn = db::open(&self.db_path).map_err(|e| AppError::Db(e.to_string()))?;
            let size = sync::backup_to(
                &conn,
                &self.db_path.with_extension("backup"),
                &gz,
                settings,
                Some(&originals_dir(&self.db_path)),
            )
            .map_err(app_error)?;
            std::io::copy(&mut std::fs::File::open(&gz).map_err(io_error)?, out)
                .map_err(io_error)?;
            out.flush().map_err(io_error)?;
            Ok(size)
        })();
        let _ = std::fs::remove_file(&gz);
        result
    }

    fn unpack(&self, input: &mut dyn Read) -> Result<Option<String>, AppError> {
        let mut conn = db::open(&self.db_path).map_err(|e| AppError::Db(e.to_string()))?;
        let restored = sync::restore_from(
            &mut conn,
            std::io::BufReader::new(input),
            &self.db_path.with_extension("restore"),
            Some(&originals_dir(&self.db_path)),
        )
        .map_err(app_error)?;
        Ok(restored.settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bennovel_core::modules::backup::BackupService;

    fn library(name: &str) -> PathBuf {
        let dir = crate::book::test_dir().join(format!("archive-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("me.sqlite3")
    }

    #[test]
    fn a_backup_brings_the_books_and_settings_back() {
        let path = library("round-trip");
        let conn = db::open(&path).unwrap();
        conn.execute_batch(
            "insert into authors (id, slug, name) values (1, 'a', 'A');
             insert into novels (id, slug, author_id, original_lang, book_key) values (1, 'b', 1, 'vi', 'k');",
        )
        .unwrap();
        let service = BackupService::new(SqliteLibraryArchive::new(path.clone()));
        let mut file = Vec::new();
        assert!(service.backup(Some(r#"{"a":1}"#), &mut file).unwrap() > 0);
        conn.execute("delete from novels", []).unwrap();
        drop(conn);
        let settings = service.restore(&mut file.as_slice()).unwrap();
        assert_eq!(settings.as_deref(), Some(r#"{"a":1}"#));
        let books: i64 = db::open(&path)
            .unwrap()
            .query_row("select count(*) from novels", [], |r| r.get(0))
            .unwrap();
        assert_eq!(books, 1);
    }

    #[test]
    fn a_file_that_is_not_a_backup_is_an_error() {
        let service = BackupService::new(SqliteLibraryArchive::new(library("junk")));
        assert!(service.restore(&mut "junk".as_bytes()).is_err());
    }

    #[test]
    fn outdated_keeps_the_word_the_app_looks_for() {
        assert_eq!(app_error(SyncError::Outdated).to_string(), "sync-outdated");
    }
}
