use super::{AiJob, AiQueueRepo, BookProgress, QueueProgress};
use crate::shared::{now_ms, AppError};

/// The AI translation queue's use cases: requests in, chapters out one at a time.
pub struct AiQueueService<R: AiQueueRepo> {
    repo: R,
}

impl<R: AiQueueRepo> AiQueueService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// Queues the chapters from `from_index` on; returns how many were added.
    pub async fn enqueue(
        &self,
        novel_id: i64,
        from_index: usize,
        lang: &str,
        style: &str,
        glossary: bool,
    ) -> Result<usize, AppError> {
        self.repo
            .enqueue(novel_id, from_index, lang, style, glossary, now_ms())
            .await
    }

    pub async fn claim(&self) -> Result<Option<AiJob>, AppError> {
        self.repo.claim().await
    }

    pub async fn finish(&self, id: i64, error: Option<&str>) -> Result<(), AppError> {
        self.repo.finish(id, error).await
    }

    pub async fn hold(&self, id: i64, error: &str) -> Result<(), AppError> {
        self.repo.hold(id, error).await
    }

    pub async fn set_paused(&self, id: i64) -> Result<(), AppError> {
        self.repo.set_paused(id).await
    }

    pub async fn recover(&self) -> Result<usize, AppError> {
        self.repo.recover().await
    }

    /// Pauses the book's waiting chapters (the running one stops through its flag).
    pub async fn pause(&self, novel_id: i64) -> Result<usize, AppError> {
        self.repo.pause(novel_id).await
    }

    /// Carries on the book's paused chapters.
    pub async fn resume(&self, novel_id: i64) -> Result<usize, AppError> {
        self.repo.requeue(novel_id, &["paused"]).await
    }

    /// Tries the book's failed chapters again; each starts from the parts it has.
    pub async fn retry(&self, novel_id: i64) -> Result<usize, AppError> {
        self.repo.requeue(novel_id, &["failed"]).await
    }

    /// Stops the book's queue: waiting, paused and running chapters are taken out.
    pub async fn cancel(&self, novel_id: i64) -> Result<usize, AppError> {
        let left: &[&str] = &["queued", "paused", "running"];
        self.repo.remove(novel_id, Some(left)).await
    }

    /// Takes the book's request out altogether, done and failed rows too.
    pub async fn clear(&self, novel_id: i64) -> Result<usize, AppError> {
        self.repo.remove(novel_id, None).await
    }

    pub async fn progress(&self, novel_id: i64) -> Result<Vec<QueueProgress>, AppError> {
        self.repo.progress(Some(novel_id)).await
    }

    /// The request a job belongs to.
    pub async fn progress_of(&self, job: &AiJob) -> Result<Option<QueueProgress>, AppError> {
        Ok(self
            .progress(job.novel_id)
            .await?
            .into_iter()
            .find(|p| p.lang == job.lang && p.style == job.style))
    }

    /// Every request with chapters left, with its book's title.
    pub async fn progress_all(&self) -> Result<Vec<BookProgress>, AppError> {
        let mut out = Vec::new();
        for progress in self.repo.progress(None).await? {
            let title = self
                .book_title(progress.novel_id)
                .await?
                .unwrap_or_default();
            out.push(BookProgress { progress, title });
        }
        Ok(out)
    }

    pub async fn book_title(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        self.repo.title(novel_id).await
    }

    /// The chapter's place in its book's reading order (0-based).
    pub async fn chapter_index(&self, chapter_id: i64) -> Result<i64, AppError> {
        self.repo.chapter_index(chapter_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeAiQueueRepo;

    fn service() -> AiQueueService<FakeAiQueueRepo> {
        AiQueueService::new(FakeAiQueueRepo::default().with_chapters(1, &[10, 11, 12]))
    }

    #[tokio::test]
    async fn chapters_go_through_one_at_a_time() {
        let s = service();
        assert_eq!(s.enqueue(1, 1, "vi", "natural", true).await.unwrap(), 2);
        let job = s.claim().await.unwrap().unwrap();
        assert_eq!(job.chapter_id, 11);
        s.finish(job.id, None).await.unwrap();
        let p = s.progress_of(&job).await.unwrap().unwrap();
        assert_eq!((p.total, p.done, p.queued), (2, 1, 1));
    }

    #[tokio::test]
    async fn a_paused_or_failed_book_carries_on() {
        let s = service();
        s.enqueue(1, 0, "vi", "natural", true).await.unwrap();
        let job = s.claim().await.unwrap().unwrap();
        s.finish(job.id, Some("bad")).await.unwrap();
        assert_eq!(s.pause(1).await.unwrap(), 2);
        assert_eq!(s.resume(1).await.unwrap(), 2);
        assert_eq!(s.retry(1).await.unwrap(), 1);
        assert_eq!(s.progress(1).await.unwrap()[0].queued, 3);
        assert_eq!(s.cancel(1).await.unwrap(), 3);
        assert!(s.progress_all().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_held_queue_waits_and_is_recovered() {
        let s = service();
        s.enqueue(1, 0, "vi", "natural", true).await.unwrap();
        let job = s.claim().await.unwrap().unwrap();
        s.hold(job.id, "no key").await.unwrap();
        let p = &s.progress_all().await.unwrap()[0];
        assert_eq!(
            (p.progress.paused, p.progress.error.as_deref()),
            (3, Some("no key"))
        );
        assert_eq!(p.title, "Book 1");
        assert_eq!(s.recover().await.unwrap(), 3);
        assert_eq!(s.clear(1).await.unwrap(), 3);
    }
}
