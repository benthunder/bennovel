use super::{AiJob, ChapterHooks, QueueProgress};
use std::sync::Arc;

/// Called as a request starts its first chapter.
pub type OnStarted = Arc<dyn Fn(String, QueueProgress) + Send + Sync>;
/// Called as a chapter starts; returns the hooks it runs with.
pub type OnBegin = Arc<dyn Fn(&AiJob, i64) -> ChapterHooks + Send + Sync>;

/// How the queue's worker tells its adapter what it does.
#[derive(Clone)]
pub struct QueueEvents {
    /// A request starts its first chapter: the book's title and the request's state.
    pub started: OnStarted,
    /// A chapter starts, with its place in reading order; returns the hooks it runs with.
    pub begin: OnBegin,
}

impl Default for QueueEvents {
    fn default() -> Self {
        Self {
            started: Arc::new(|_, _| {}),
            begin: Arc::new(|_, _| ChapterHooks::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_runs_chapters_with_default_hooks() {
        let job = AiJob {
            id: 1,
            novel_id: 1,
            chapter_id: 1,
            lang: "vi".into(),
            style: "natural".into(),
            glossary: true,
        };
        let hooks = (QueueEvents::default().begin)(&job, 0);
        assert!(hooks.stop.is_none() && !hooks.learn_found_later);
    }
}
