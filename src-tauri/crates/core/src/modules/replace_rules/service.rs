use super::{ReplaceRulesRepo, Rule};
use crate::shared::{now_ms, AppError};

/// Lists of imported books use the "book" scope, keyed by `book_key`.
const BOOK_SCOPE: &str = "book";

/// Use cases of replace rules; knows nothing about Tauri or SQL.
pub struct ReplaceRulesService<R: ReplaceRulesRepo> {
    repo: R,
}

impl<R: ReplaceRulesRepo> ReplaceRulesService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// The saved list, or None when this book and language never had one here.
    pub async fn get(&self, novel_id: i64, lang: &str) -> Result<Option<Vec<Rule>>, AppError> {
        let Some(key) = self.repo.book_key(novel_id).await? else {
            return Ok(None);
        };
        let json = self.repo.find(BOOK_SCOPE, &key, lang).await?;
        Ok(json.map(|j| serde_json::from_str(&j).unwrap_or_default()))
    }

    /// Replaces the list; an empty one is kept so the removal syncs.
    pub async fn set(&self, novel_id: i64, lang: &str, rules: &[Rule]) -> Result<(), AppError> {
        let Some(key) = self.repo.book_key(novel_id).await? else {
            return Ok(());
        };
        let json = serde_json::to_string(rules).unwrap_or_else(|_| "[]".into());
        self.repo
            .save(BOOK_SCOPE, &key, lang, &json, now_ms())
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeReplaceRulesRepo;

    fn service() -> ReplaceRulesService<FakeReplaceRulesRepo> {
        ReplaceRulesService::new(FakeReplaceRulesRepo::default().with_book(5, "k5"))
    }

    fn rule(find: &str, replace: &str) -> Rule {
        Rule {
            find: find.into(),
            replace: replace.into(),
        }
    }

    #[tokio::test]
    async fn saves_per_book_and_language() {
        let s = service();
        assert_eq!(s.get(5, "vi").await.unwrap(), None);
        s.set(5, "vi", &[rule("Lâm", "Lin"), rule("a", "")])
            .await
            .unwrap();
        assert_eq!(
            s.get(5, "vi").await.unwrap(),
            Some(vec![rule("Lâm", "Lin"), rule("a", "")])
        );
        assert_eq!(s.get(5, "en").await.unwrap(), None);
    }

    #[tokio::test]
    async fn stores_lists_under_the_book_scope_and_key() {
        let s = service();
        s.set(5, "vi", &[rule("x", "y")]).await.unwrap();
        assert_eq!(
            s.repo.saved("book", "k5", "vi").as_deref(),
            Some(r#"[{"find":"x","replace":"y"}]"#)
        );
    }

    #[tokio::test]
    async fn an_emptied_list_is_kept() {
        let s = service();
        s.set(5, "vi", &[rule("x", "y")]).await.unwrap();
        s.set(5, "vi", &[]).await.unwrap();
        assert_eq!(s.get(5, "vi").await.unwrap(), Some(vec![]));
    }

    #[tokio::test]
    async fn a_book_not_in_the_library_has_no_list() {
        let s = service();
        s.set(99, "vi", &[rule("x", "y")]).await.unwrap();
        assert_eq!(s.get(99, "vi").await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_broken_saved_list_reads_as_empty() {
        let s = service();
        s.repo
            .save("book", "k5", "vi", "not json", 0)
            .await
            .unwrap();
        assert_eq!(s.get(5, "vi").await.unwrap(), Some(vec![]));
    }
}
