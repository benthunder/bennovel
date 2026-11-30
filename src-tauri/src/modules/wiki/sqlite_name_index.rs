use crate::library::{db, wiki};
use bennovel_core::modules::wiki::NameIndex;
use bennovel_core::shared::AppError;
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

impl NameIndex for SqliteNameIndex {
    async fn reindex(&self, novel_id: i64, lang: &str) -> Result<(), AppError> {
        let path = self.db_path.clone();
        let lang = lang.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = db::open(&path).map_err(|e| AppError::Db(e.to_string()))?;
            wiki::index_names(&conn, None, novel_id, &lang)?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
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
        SqliteNameIndex::new(path).reindex(1, "vi").await.unwrap();
    }
}
