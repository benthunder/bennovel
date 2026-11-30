use crate::library::{db, wiki};
use bennovel_core::modules::wiki::NameIndex;
use bennovel_core::shared::AppError;
use rusqlite::Connection;
use std::path::PathBuf;

/// `NameIndex` on the library file (legacy `wiki::index_names`).
// why: the names table keeps sqlite-vec vectors; it moves with the translator.
pub struct SqliteNameIndex {
    db_path: PathBuf,
}

impl SqliteNameIndex {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

impl SqliteNameIndex {
    /// Runs `f` on the library file on a blocking thread.
    async fn with_conn(
        &self,
        f: impl FnOnce(&Connection) -> Result<(), AppError> + Send + 'static,
    ) -> Result<(), AppError> {
        let path = self.db_path.clone();
        tokio::task::spawn_blocking(move || {
            let conn = db::open(&path).map_err(|e| AppError::Db(e.to_string()))?;
            f(&conn)
        })
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
    }
}

impl NameIndex for SqliteNameIndex {
    async fn reindex(&self, novel_id: i64, lang: &str) -> Result<(), AppError> {
        let lang = lang.to_string();
        self.with_conn(move |conn| {
            wiki::index_names(conn, None, novel_id, &lang)?;
            Ok(())
        })
        .await
    }

    async fn move_entry(&self, from: &str, into: &str) -> Result<(), AppError> {
        let (from, into) = (from.to_string(), into.to_string());
        self.with_conn(move |conn| {
            conn.execute(
                "update wiki_names set entry_uid = ?2 where entry_uid = ?1",
                [from, into],
            )
            .map_err(|e| AppError::Db(e.to_string()))?;
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reindexes_a_migrated_library() {
        let path =
            crate::book::test_dir().join(format!("name-index-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        db::open(&path).unwrap();
        let names = SqliteNameIndex::new(path);
        names.reindex(1, "vi").await.unwrap();
        names.move_entry("a", "b").await.unwrap();
    }
}
