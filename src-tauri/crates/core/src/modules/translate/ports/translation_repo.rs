use super::super::{DraftText, Mark, PublishedText, Version};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the AI texts saved for a book's chapters.
pub trait TranslationRepo: Send + Sync {
    /// The id of the book's chapter at `index` (0-based reading order).
    fn chapter_at(
        &self,
        novel_id: i64,
        index: usize,
    ) -> impl Future<Output = Result<Option<i64>, AppError>> + Send;

    /// The chapter's published AI text in `lang` and `style`.
    fn published(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> impl Future<Output = Result<Option<PublishedText>, AppError>> + Send;

    /// The draft's title and its paragraphs so far with their positions; None when
    /// there is no draft.
    fn draft(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> impl Future<Output = Result<Option<DraftText>, AppError>> + Send;

    /// Per language and style, the chapters with a published AI text, newest first.
    fn versions(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<Version>, AppError>> + Send;

    /// Every chapter's published AI texts, in reading order, newest first within one.
    fn marks(&self, novel_id: i64) -> impl Future<Output = Result<Vec<Mark>, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeTranslationRepo;

    fn assert_port<T: TranslationRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeTranslationRepo::default());
    }
}
