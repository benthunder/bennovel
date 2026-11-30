use crate::modules::wiki::KeptFacts;
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the wiki facts translations found per chapter, and which chapters
/// the wiki has read.
pub trait ChapterFactsRepo: Send + Sync {
    /// Books with facts kept for a chapter their wiki has not read.
    fn pending_books(&self) -> impl Future<Output = Result<Vec<i64>, AppError>> + Send;

    /// A book's facts for chapters not read yet, in reading order (newest first per chapter).
    fn kept(&self, novel_id: i64) -> impl Future<Output = Result<Vec<KeptFacts>, AppError>> + Send;

    /// Every chapter's facts in `lang`, as (chapter number, facts), in reading order.
    fn facts_in(
        &self,
        novel_id: i64,
        lang: &str,
    ) -> impl Future<Output = Result<Vec<(i64, Vec<String>)>, AppError>> + Send;

    /// Keeps what a chapter's translation found in `lang`, over what it found before.
    fn keep(
        &self,
        chapter_id: i64,
        lang: &str,
        found: &[String],
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Whether the wiki has read chapter `chapter_id`.
    fn learnt(&self, chapter_id: i64) -> impl Future<Output = Result<bool, AppError>> + Send;

    fn mark_learnt(
        &self,
        chapter_id: i64,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// A chapter's place in reading order, from 1.
    fn chapter_number(
        &self,
        chapter_id: i64,
    ) -> impl Future<Output = Result<Option<i64>, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeChapterFactsRepo;

    fn assert_port<T: ChapterFactsRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeChapterFactsRepo::default());
    }
}
