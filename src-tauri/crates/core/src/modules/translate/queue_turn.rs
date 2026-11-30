use super::QueueProgress;
use crate::ai_kit::AiError;

/// What one turn of the queue's worker did.
#[derive(Debug)]
pub enum QueueTurn {
    /// Nothing was queued.
    Idle,
    /// A chapter is through (done or failed): its request's state, and the book's title
    /// when it was the request's last chapter.
    Did(QueueProgress, Option<String>),
    /// The LLM can't be used: the book's chapters wait with this error.
    Paused(i64, AiError),
    /// The user paused or stopped the book half way through a chapter.
    Stopped(i64),
}
