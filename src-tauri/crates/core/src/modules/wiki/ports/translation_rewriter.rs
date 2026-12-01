use crate::modules::replace_rules::Rule;
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: writes names over in a book's Vietnamese translations.
pub trait TranslationRewriter: Send + Sync {
    /// Applies `rules` (find → replace, whole words) to every translated paragraph and
    /// chapter title; returns how many changed.
    fn rewrite(
        &self,
        novel_id: i64,
        rules: &[Rule],
    ) -> impl Future<Output = Result<usize, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeTranslationRewriter;

    fn assert_port<T: TranslationRewriter>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeTranslationRewriter::default());
    }
}
