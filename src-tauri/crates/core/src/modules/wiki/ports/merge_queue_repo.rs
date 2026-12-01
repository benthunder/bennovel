use crate::modules::wiki::{MergeAnswer, MergeBlock, MergeRun};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the blocks of each book's AI merge run, kept in the library so a run
/// cut short carries on. A block is queued, running, done, failed or paused.
pub trait MergeQueueRepo: Send + Sync {
    /// The book's blocks not done yet.
    fn left(&self, novel_id: i64) -> impl Future<Output = Result<i64, AppError>> + Send;

    /// Replaces the book's run with `blocks` (entry uids), all queued.
    fn replace(
        &self,
        novel_id: i64,
        blocks: &[Vec<String>],
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Adds `blocks` (entry uids) to the book's run, queued, after its blocks.
    fn add(
        &self,
        novel_id: i64,
        blocks: &[Vec<String>],
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// The entry uids of each of the book's blocks, whatever their state.
    fn blocks(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<Vec<String>>, AppError>> + Send;

    /// Queues again the book's blocks in one of `states`, without their error.
    fn requeue(
        &self,
        novel_id: i64,
        states: &[&str],
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// The book's queued blocks wait (the running ones finish).
    fn pause(&self, novel_id: i64) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// Ends the book's run.
    fn clear(&self, novel_id: i64) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// Marks the next queued block running and returns it, in the order they came.
    fn claim(&self) -> impl Future<Output = Result<Option<MergeBlock>, AppError>> + Send;

    /// Keeps a running block's answer, or why it failed; left alone when the run was
    /// cleared or started again meanwhile.
    fn finish(
        &self,
        block: &MergeBlock,
        answer: Result<&[MergeAnswer], &str>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// The LLM can't be used now: the block and the book's queued ones wait with `error`.
    fn hold(
        &self,
        block: &MergeBlock,
        error: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Every queued block waits with `error`; returns the books held.
    fn hold_all(&self, error: &str) -> impl Future<Output = Result<Vec<i64>, AppError>> + Send;

    /// Blocks left running when the app closed, and those held for the LLM, are queued
    /// again; the ones the user paused wait.
    fn recover(&self) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// The book's counts by state, without the groups; the error of a paused block
    /// first, else of a failed one.
    fn counts(&self, novel_id: i64) -> impl Future<Output = Result<MergeRun, AppError>> + Send;

    /// The answers of the book's done blocks, as (idx, answers), by idx.
    fn answers(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<(i64, Vec<MergeAnswer>)>, AppError>> + Send;

    /// Rewrites a done block's answers.
    fn set_answers(
        &self,
        novel_id: i64,
        idx: i64,
        answers: &[MergeAnswer],
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeMergeQueueRepo;

    fn assert_port<T: MergeQueueRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeMergeQueueRepo::default());
    }
}
