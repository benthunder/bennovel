use super::super::{AiJob, QueueProgress};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the AI translation queue, one row per chapter, kept in the library so
/// a queue cut short carries on. A row is queued, running, paused, done or failed.
pub trait AiQueueRepo: Send + Sync {
    /// Queues the book's chapters from `from_index` (0-based) on that have their own
    /// text and no published AI text in `lang` and `style`; done and failed rows of
    /// that request go first, paused ones are queued again. Returns how many were added.
    fn enqueue(
        &self,
        novel_id: i64,
        from_index: usize,
        lang: &str,
        style: &str,
        glossary: bool,
        now: i64,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// Marks the next queued chapter running and returns it: requests in the order they
    /// came, chapters in reading order.
    fn claim(&self) -> impl Future<Output = Result<Option<AiJob>, AppError>> + Send;

    /// The chapter is done, or failed with `error`.
    fn finish(
        &self,
        id: i64,
        error: Option<&str>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// The LLM can't be used now: the chapter and every queued one wait with `error`.
    fn hold(&self, id: i64, error: &str) -> impl Future<Output = Result<(), AppError>> + Send;

    /// A running chapter the user paused half way waits; left alone when it is gone.
    fn set_paused(&self, id: i64) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Chapters left running, and those held for the LLM, are queued again.
    fn recover(&self) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// Queues again the book's chapters in one of `states`, without their error.
    fn requeue(
        &self,
        novel_id: i64,
        states: &[&str],
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// The book's queued chapters wait.
    fn pause(&self, novel_id: i64) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// Takes the book's rows in one of `states` out, or all of them for None.
    fn remove(
        &self,
        novel_id: i64,
        states: Option<&[&str]>,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// Per request, the counts by state: the book's newest first, or for None every
    /// request with chapters left, oldest first.
    fn progress(
        &self,
        novel_id: Option<i64>,
    ) -> impl Future<Output = Result<Vec<QueueProgress>, AppError>> + Send;

    /// The book's title in its own language.
    fn title(&self, novel_id: i64)
        -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// The chapter's place in its book's reading order (0-based).
    fn chapter_index(&self, chapter_id: i64) -> impl Future<Output = Result<i64, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeAiQueueRepo;

    fn assert_port<T: AiQueueRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeAiQueueRepo::default());
    }
}
