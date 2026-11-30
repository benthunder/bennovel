use super::super::{
    ChapterVersion, DraftPart, DraftText, Mark, PublishedText, SavedText, SourceText, Version,
};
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

    /// The positions of the chapter's AI blocks in `lang` and `style`, in order.
    fn positions(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> impl Future<Output = Result<Vec<i64>, AppError>> + Send;

    /// Per language and style, the chapters with a published AI text, newest first.
    fn versions(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<Version>, AppError>> + Send;

    /// Every chapter's published AI texts, in reading order, newest first within one.
    fn marks(&self, novel_id: i64) -> impl Future<Output = Result<Vec<Mark>, AppError>> + Send;

    /// The chapter's own text, preferring the book's language and its original.
    fn source(
        &self,
        chapter_id: i64,
    ) -> impl Future<Output = Result<Option<SourceText>, AppError>> + Send;

    /// The book's glossary in `lang`: (term, name to use), by term, at most 200.
    fn glossary(
        &self,
        novel_id: i64,
        lang: &str,
    ) -> impl Future<Output = Result<Vec<(String, String)>, AppError>> + Send;

    /// Publishes an AI text: the row and its blocks change together.
    fn save(&self, text: &SavedText) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Puts paragraphs (with their positions) into the published version, if there is
    /// one; an empty paragraph leaves its block as it is. Returns whether it was there.
    fn patch_published(
        &self,
        at: &ChapterVersion,
        blocks: &[(i64, String)],
    ) -> impl Future<Output = Result<bool, AppError>> + Send;

    /// Writes a part's blocks (and the pictures given) into the chapter's draft; a
    /// version already published is left as it is. Returns whether it was written.
    fn place_draft(&self, part: &DraftPart) -> impl Future<Output = Result<bool, AppError>> + Send;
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
