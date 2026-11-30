use crate::modules::replace_rules::ReplaceRulesRepo;
use crate::shared::AppError;
use std::collections::HashMap;
use std::sync::Mutex;

/// In-memory `ReplaceRulesRepo`: books by id → key, lists by (scope, key, lang).
#[derive(Default)]
pub struct FakeReplaceRulesRepo {
    books: HashMap<i64, String>,
    lists: Mutex<HashMap<(String, String, String), String>>,
}

impl FakeReplaceRulesRepo {
    pub fn with_book(mut self, novel_id: i64, book_key: &str) -> Self {
        self.books.insert(novel_id, book_key.to_string());
        self
    }

    /// The saved JSON of a list, as the service wrote it.
    pub fn saved(&self, scope: &str, key: &str, lang: &str) -> Option<String> {
        let id = (scope.to_string(), key.to_string(), lang.to_string());
        self.lists.lock().unwrap().get(&id).cloned()
    }
}

impl ReplaceRulesRepo for FakeReplaceRulesRepo {
    async fn book_key(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        Ok(self.books.get(&novel_id).cloned())
    }

    async fn find(&self, scope: &str, key: &str, lang: &str) -> Result<Option<String>, AppError> {
        Ok(self.saved(scope, key, lang))
    }

    async fn save(
        &self,
        scope: &str,
        key: &str,
        lang: &str,
        rules: &str,
        _updated_at: i64,
    ) -> Result<(), AppError> {
        let id = (scope.to_string(), key.to_string(), lang.to_string());
        self.lists.lock().unwrap().insert(id, rules.to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn keeps_what_was_saved() {
        let repo = FakeReplaceRulesRepo::default().with_book(1, "k");
        assert_eq!(repo.book_key(1).await.unwrap().as_deref(), Some("k"));
        repo.save("book", "k", "vi", "[]", 0).await.unwrap();
        assert_eq!(
            repo.find("book", "k", "vi").await.unwrap().as_deref(),
            Some("[]")
        );
    }
}
