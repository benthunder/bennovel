use crate::modules::books::{original_in, originals_dir, ORIGINAL_EXTS};
use crate::shared::{block_on, migrate_copy, migrate_library_file, open_sqlite};
use bennovel_core::modules::backup::LibraryArchive;
use bennovel_core::shared::AppError;
use bennovel_migration::schema_version;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use rusqlite::{params, Connection, OptionalExtension};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Where a backup keeps the app's own settings (language, reader settings…), as JSON.
const APP_SETTINGS: &str = "app_settings";

/// Originals bigger than this stay out of a backup (SQLite's limit for one value).
const MAX_ORIGINAL: u64 = 1_000_000_000;

/// `LibraryArchive` on the library file: a gzipped SQLite copy holding everything in the
/// library (LLM settings included) but the AI queue, with the app's settings and the
/// kept PDF/DjVu originals (table `book_files`). Restoring puts that copy back as it is.
// why: VACUUM INTO, blob streams and the backup API are SQLite file operations SeaORM
// can't express.
pub struct SqliteLibraryArchive {
    db_path: PathBuf,
}

impl SqliteLibraryArchive {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

fn db_error(e: rusqlite::Error) -> AppError {
    AppError::Db(e.to_string())
}

fn io_error(e: std::io::Error) -> AppError {
    AppError::Other(e.to_string())
}

/// The library file, brought up to date, through rusqlite.
fn open_library(path: &Path) -> Result<Connection, AppError> {
    block_on(|| migrate_library_file(path))?;
    open_sqlite(path).map_err(db_error)
}

/// Runs `work` with scratch path `tmp`, removing it afterwards whatever happened.
fn with_scratch<T>(tmp: &Path, work: impl FnOnce() -> Result<T, AppError>) -> Result<T, AppError> {
    let _ = std::fs::remove_file(tmp);
    let result = work();
    let _ = std::fs::remove_file(tmp);
    result
}

impl LibraryArchive for SqliteLibraryArchive {
    fn pack(&self, settings: Option<&str>, out: &mut dyn Write) -> Result<u64, AppError> {
        let tmp = self.db_path.with_extension("backup");
        with_scratch(&tmp, || {
            let conn = open_library(&self.db_path)?;
            conn.execute("vacuum into ?1", [tmp.to_string_lossy()])
                .map_err(db_error)?;
            drop(conn);
            let copy = Connection::open(&tmp).map_err(db_error)?;
            prepare_copy(&copy, settings, &originals_dir(&self.db_path))?;
            drop(copy);
            let mut enc = GzEncoder::new(CountingWriter::new(out), Compression::default());
            std::io::copy(&mut std::fs::File::open(&tmp).map_err(io_error)?, &mut enc)
                .map_err(io_error)?;
            let mut out = enc.finish().map_err(io_error)?;
            out.flush().map_err(io_error)?;
            Ok(out.written)
        })
    }

    fn unpack(&self, input: &mut dyn Read) -> Result<Option<String>, AppError> {
        let tmp = self.db_path.with_extension("restore");
        let originals = originals_dir(&self.db_path);
        let staged = originals.with_extension("restoring");
        let result = with_scratch(&tmp, || {
            let mut file = std::io::BufWriter::new(std::fs::File::create(&tmp).map_err(io_error)?);
            std::io::copy(&mut GzDecoder::new(input), &mut file).map_err(io_error)?;
            file.flush().map_err(io_error)?;
            drop(file);
            let settings = open_copy(&tmp, &staged)?;
            let mut conn = open_library(&self.db_path)?;
            conn.restore("main", &tmp, None::<fn(rusqlite::backup::Progress)>)
                .map_err(db_error)?;
            replace_dir(&originals, &staged).map_err(io_error)?;
            Ok(settings)
        });
        let _ = std::fs::remove_dir_all(&staged);
        result
    }
}

/// Readies a fresh copy of the library for a backup: the AI queue out (a restore
/// doesn't restart it), the app's settings and the kept originals in.
fn prepare_copy(
    copy: &Connection,
    settings: Option<&str>,
    originals: &Path,
) -> Result<(), AppError> {
    write_copy(copy, settings).map_err(db_error)?;
    pack_originals(copy, originals)?;
    copy.execute("vacuum", []).map_err(db_error)?;
    Ok(())
}

/// The AI queue out and the app's settings in.
fn write_copy(copy: &Connection, settings: Option<&str>) -> rusqlite::Result<()> {
    copy.execute_batch(
        "delete from ai_jobs; delete from ai_parts; delete from ai_books;
         delete from wiki_merge_blocks;",
    )?;
    copy.execute("delete from sync_state where key = ?1", [APP_SETTINGS])?;
    if let Some(settings) = settings {
        copy.execute(
            "insert into sync_state (key, value) values (?1, ?2)",
            [APP_SETTINGS, settings],
        )?;
    }
    Ok(())
}

/// Brings an unpacked backup at `tmp` up to this app's schema, takes its settings and
/// writes its originals into `staged`; it is then ready to replace the library.
fn open_copy(tmp: &Path, staged: &Path) -> Result<Option<String>, AppError> {
    block_on(|| migrate_copy(tmp))?;
    let copy = open_sqlite(tmp).map_err(db_error)?;
    let version: i64 = copy
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(db_error)?;
    if version as usize > schema_version() {
        // The app looks for this word to ask for an update.
        return Err(AppError::Invalid("sync-outdated".into()));
    }
    let settings = copy
        .query_row(
            "select value from sync_state where key = ?1",
            [APP_SETTINGS],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_error)?;
    copy.execute("delete from sync_state where key = ?1", [APP_SETTINGS])
        .map_err(db_error)?;
    let _ = std::fs::remove_dir_all(staged);
    std::fs::create_dir_all(staged).map_err(io_error)?;
    unpack_originals(&copy, staged)?;
    copy.execute_batch("drop table if exists book_files")
        .map_err(db_error)?;
    copy.pragma_update(None, "journal_mode", "DELETE")
        .map_err(db_error)?;
    copy.execute("vacuum", []).map_err(db_error)?;
    Ok(settings)
}

/// Copies the kept originals of the books in `copy` into its `book_files` table,
/// streamed (a PDF can be hundreds of MB).
fn pack_originals(copy: &Connection, dir: &Path) -> Result<(), AppError> {
    copy.execute_batch(
        "create table book_files (novel_id integer primary key, ext text not null, data blob not null)",
    )
    .map_err(db_error)?;
    let ids: Vec<i64> = copy
        .prepare("select id from novels")
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .map_err(db_error)?;
    for id in ids {
        let Some(path) = original_in(dir, id) else {
            continue;
        };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("pdf");
        let mut file = std::fs::File::open(&path).map_err(io_error)?;
        let len = file.metadata().map_err(io_error)?.len();
        if len > MAX_ORIGINAL {
            continue;
        }
        copy.execute(
            "insert into book_files (novel_id, ext, data) values (?1, ?2, zeroblob(?3))",
            params![id, ext, len as i64],
        )
        .map_err(db_error)?;
        let mut blob = copy
            .blob_open("main", "book_files", "data", id, false)
            .map_err(db_error)?;
        std::io::copy(&mut file, &mut blob).map_err(io_error)?;
    }
    Ok(())
}

/// Writes the originals a backup copy carries (`book_files`) into `dir`.
fn unpack_originals(copy: &Connection, dir: &Path) -> Result<(), AppError> {
    let packed: bool = copy
        .query_row(
            "select exists (select 1 from sqlite_master where type = 'table' and name = 'book_files')",
            [],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    if !packed {
        return Ok(());
    }
    let files: Vec<(i64, String)> = copy
        .prepare("select novel_id, ext from book_files")
        .and_then(|mut s| {
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()
        })
        .map_err(db_error)?;
    for (id, ext) in files {
        if !ORIGINAL_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let mut blob = copy
            .blob_open("main", "book_files", "data", id, true)
            .map_err(db_error)?;
        let mut file = std::fs::File::create(dir.join(format!("{id}.{ext}"))).map_err(io_error)?;
        std::io::copy(&mut blob, &mut file).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
    }
    Ok(())
}

/// Puts the folder `staged` in place of `dir`, the old one removed once swapped.
fn replace_dir(dir: &Path, staged: &Path) -> std::io::Result<()> {
    let old = dir.with_extension("replaced");
    let _ = std::fs::remove_dir_all(&old);
    if dir.exists() {
        std::fs::rename(dir, &old)?;
    }
    std::fs::rename(staged, dir)?;
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// Counts the bytes written through it (the backup's size).
struct CountingWriter<'a> {
    inner: &'a mut dyn Write,
    written: u64,
}

impl<'a> CountingWriter<'a> {
    fn new(inner: &'a mut dyn Write) -> Self {
        Self { inner, written: 0 }
    }
}

impl Write for CountingWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{book, import, llm_config, save_llm, ScannedBook};
    use bennovel_book_files::BookFormat;
    use bennovel_core::modules::backup::BackupService;

    fn library(name: &str) -> PathBuf {
        let dir = bennovel_book_files::testing::test_dir()
            .join(format!("archive-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("me.sqlite3")
    }

    fn service(path: &Path) -> BackupService<SqliteLibraryArchive> {
        BackupService::new(SqliteLibraryArchive::new(path.to_path_buf()))
    }

    fn chapters(path: &Path) -> Vec<(i64, i64)> {
        open_library(path)
            .unwrap()
            .prepare("select novel_id, number from chapters order by novel_id, number")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn a_restore_puts_the_library_back_exactly_as_backed_up() {
        let (conn, novel) = book("archive-exact");
        let path = PathBuf::from(conn.path().unwrap());
        conn.execute(
            "insert into reading_history (novel_id, chapter_id, chapter_number, lang, progress, last_read_at)
             values (?1, 11, 2, 'en', 0.5, '2026-01-01')",
            [novel],
        )
        .unwrap();
        let before = chapters(&path);
        let mut file = Vec::new();
        let size = service(&path)
            .backup(Some(r#"{"uiLang":"vi"}"#), &mut file)
            .unwrap();
        assert_eq!(size, file.len() as u64);

        // Since then: a chapter more, then the book deleted.
        conn.execute(
            "insert into chapters (novel_id, number) values (?1, 3)",
            [novel],
        )
        .unwrap();
        conn.execute("delete from novels where id = ?1", [novel])
            .unwrap();

        let settings = service(&path).restore(&mut file.as_slice()).unwrap();
        assert_eq!(settings.as_deref(), Some(r#"{"uiLang":"vi"}"#));
        assert_eq!(chapters(&path), before);
        let progress: f64 = conn
            .query_row("select progress from reading_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(progress, 0.5);
        // The app's settings don't stay in the library.
        let kept: i64 = conn
            .query_row(
                "select count(*) from sync_state where key = ?1",
                [APP_SETTINGS],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, 0);
    }

    #[test]
    fn a_backup_carries_the_llm_settings_to_a_new_device() {
        let (conn, _) = book("archive-llm");
        save_llm(&conn, &llm_config());
        let mut file = Vec::new();
        service(Path::new(conn.path().unwrap()))
            .backup(None, &mut file)
            .unwrap();
        let other = library("llm-new");
        assert_eq!(service(&other).restore(&mut file.as_slice()).unwrap(), None);
        let key: String = open_library(&other)
            .unwrap()
            .query_row("select api_key from llm_config", [], |r| r.get(0))
            .unwrap();
        assert_eq!(key, "sk-secret");
    }

    #[test]
    fn a_restored_pdf_keeps_its_original_and_its_chapters() {
        let a = library("pdf-a");
        let c = library("pdf-c");
        let conn_a = open_library(&a).unwrap();
        let id = import(&conn_a, BookFormat::Pdf, &mut ScannedBook, "sach.pdf");
        let (dir_a, dir_c) = (originals_dir(&a), originals_dir(&c));
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_c).unwrap();
        let pdf: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(dir_a.join(format!("{id}.pdf")), &pdf).unwrap();
        // C has an original of its own, gone once A's library is restored there.
        std::fs::write(dir_c.join("99.pdf"), b"other").unwrap();

        let mut file = Vec::new();
        service(&a).backup(None, &mut file).unwrap();
        service(&c).restore(&mut file.as_slice()).unwrap();

        assert_eq!(chapters(&c), chapters(&a));
        assert_eq!(std::fs::read(dir_c.join(format!("{id}.pdf"))).unwrap(), pdf);
        assert!(!dir_c.join("99.pdf").exists());
        let left: i64 = open_library(&c)
            .unwrap()
            .query_row(
                "select count(*) from sqlite_master where name = 'book_files'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn refuses_a_backup_from_a_newer_app() {
        let path = library("newer");
        let conn = open_library(&path).unwrap();
        conn.pragma_update(None, "user_version", schema_version() as i64 + 1)
            .unwrap();
        drop(conn);
        let mut file = Vec::new();
        service(&path).backup(None, &mut file).unwrap();
        let other = library("newer-in");
        let err = service(&other).restore(&mut file.as_slice()).unwrap_err();
        assert_eq!(err.to_string(), "sync-outdated");
    }

    #[test]
    fn a_file_that_is_not_a_backup_is_an_error() {
        assert!(service(&library("junk"))
            .restore(&mut "junk".as_bytes())
            .is_err());
    }
}
