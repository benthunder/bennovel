use crate::modules::wiki::Paragraph;
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: a book's paragraphs, original (`raw`) or Vietnamese translation, as
/// sentences.
pub trait PassageRepo: Send + Sync {
    /// Text paragraphs that hold `name` as written or flattened (`spelling::loose_ascii`),
    /// chapter `first` (an id) before the others, then in reading order; `limit` at most.
    fn paragraphs_with(
        &self,
        novel_id: i64,
        name: &str,
        raw: bool,
        first: Option<i64>,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<Paragraph>, AppError>> + Send;

    /// The paragraph at `position` of a chapter: the original, or the Vietnamese
    /// translation (any style); empty when missing.
    fn sentences_at(
        &self,
        chapter_id: i64,
        position: i64,
        raw: bool,
    ) -> impl Future<Output = Result<Vec<String>, AppError>> + Send;

    /// The id of the chapter at `index` in reading order (from 0).
    fn chapter_at(
        &self,
        novel_id: i64,
        index: usize,
    ) -> impl Future<Output = Result<Option<i64>, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakePassageRepo;

    fn assert_port<T: PassageRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakePassageRepo::default());
    }
}
