use crate::modules::ocr::OcrProgress;
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: each book's OCR progress and the chapters' original text.
pub trait OcrRepo: Send + Sync {
    /// Book `novel_id`'s progress; None when it was never queued.
    fn progress(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Option<OcrProgress>, AppError>> + Send;

    fn set_progress(
        &self,
        novel_id: i64,
        progress: OcrProgress,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// The books still to check, by id, with the next chapter index.
    fn queued(&self) -> impl Future<Output = Result<Vec<(i64, usize)>, AppError>> + Send;

    /// The book's title in its own language; None for a deleted book.
    fn title(&self, novel_id: i64)
        -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// At once: chapter `number`'s original text becomes `paragraphs` (of `words`
    /// words), and the book's progress `next`.
    fn save_chapter(
        &self,
        novel_id: i64,
        number: i64,
        paragraphs: &[String],
        words: i64,
        next: OcrProgress,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeOcrRepo;

    fn assert_port<T: OcrRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeOcrRepo::default());
    }
}
