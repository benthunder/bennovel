use super::{migrate_schema, open_sqlite};
use bennovel_core::shared::AppError;
use rusqlite::Connection;
use std::path::PathBuf;

/// Runs `f` on a rusqlite connection to the library file, on a blocking thread.
// why: sqlite-vec is only reachable through rusqlite (see `SqliteNameIndex`).
pub async fn with_library<T: Send + 'static>(
    path: PathBuf,
    f: impl FnOnce(&Connection) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    migrate_schema(&path).await?;
    tokio::task::spawn_blocking(move || {
        let conn = open_sqlite(&path).map_err(sqlite_err)?;
        f(&conn)
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?
}

/// A rusqlite error as the core sees it.
pub fn sqlite_err(e: rusqlite::Error) -> AppError {
    AppError::Db(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn runs_on_a_migrated_library() {
        let path = bennovel_book_files::testing::test_dir()
            .join(format!("with-library-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let n = with_library(path, |conn| {
            conn.query_row("select count(*) from wiki_entries", [], |r| {
                r.get::<_, i64>(0)
            })
            .map_err(sqlite_err)
        })
        .await
        .unwrap();
        assert_eq!(n, 0);
    }
}
