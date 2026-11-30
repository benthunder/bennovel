use crate::shared::AppError;
use std::future::Future;

/// Outbound port: where rule lists are stored. Lists are keyed by (scope, key, lang).
pub trait ReplaceRulesRepo: Send + Sync {
    /// The device-independent key of a book, None when it isn't in the library.
    fn book_key(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// The saved JSON list, if any.
    fn find(
        &self,
        scope: &str,
        key: &str,
        lang: &str,
    ) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// Inserts or replaces the JSON list.
    fn save(
        &self,
        scope: &str,
        key: &str,
        lang: &str,
        rules: &str,
        updated_at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::testing::test_db;
    use crate::modules::replace_rules::adapters::SeaOrmReplaceRulesRepo;

    fn assert_port<T: ReplaceRulesRepo>(_: &T) {}

    #[tokio::test]
    async fn the_sea_orm_adapter_implements_the_port() {
        assert_port(&SeaOrmReplaceRulesRepo::new(test_db().await));
    }
}
