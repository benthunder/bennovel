use crate::library::{db, smart_merge};
use bennovel_core::modules::replace_rules::Rule;
use bennovel_core::modules::wiki::TranslationRewriter;
use bennovel_core::shared::AppError;
use std::path::PathBuf;

/// `TranslationRewriter` on the library file (legacy `smart_merge::rewrite`).
// why: segments and chapter translations aren't SeaORM entities yet; they move with
// the translator.
pub struct SqliteTranslationRewriter {
    db_path: PathBuf,
}

impl SqliteTranslationRewriter {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

impl TranslationRewriter for SqliteTranslationRewriter {
    async fn rewrite(&self, novel_id: i64, rules: &[Rule]) -> Result<usize, AppError> {
        let path = self.db_path.clone();
        let rules = rules.to_vec();
        tokio::task::spawn_blocking(move || {
            let conn = db::open(&path).map_err(|e| AppError::Db(e.to_string()))?;
            smart_merge::rewrite(&conn, novel_id, &rules).map_err(|e| AppError::Db(e.to_string()))
        })
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_book_without_translations_changes_nothing() {
        let path = crate::book::test_dir().join(format!("rewriter-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        db::open(&path).unwrap();
        let rule = Rule {
            find: "Lâm Động".into(),
            replace: "Lâm Đông".into(),
        };
        let n = SqliteTranslationRewriter::new(path)
            .rewrite(1, &[rule])
            .await
            .unwrap();
        assert_eq!(n, 0);
    }
}
