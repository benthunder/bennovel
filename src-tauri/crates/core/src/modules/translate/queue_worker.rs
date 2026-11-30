use super::{
    AiQueueRepo, AiQueueService, BookMemory, ChapterHooks, ChapterService, PartCacheRepo,
    QueueEvents, QueueTurn, TranslateSettingsRepo, TranslationRepo,
};
use crate::ai_kit::{AiError, Chat};
use crate::shared::AppError;
use std::sync::Arc;

/// Works through the AI queue, a chapter per turn, with the chapter translation.
pub struct QueueWorker<Q: AiQueueRepo, T, P, S: TranslateSettingsRepo, M> {
    queue: AiQueueService<Q>,
    chapters: ChapterService<T, P, S, M>,
}

impl<Q, T, P, S, M> QueueWorker<Q, T, P, S, M>
where
    Q: AiQueueRepo,
    T: TranslationRepo + 'static,
    P: PartCacheRepo + 'static,
    S: TranslateSettingsRepo,
    M: BookMemory + 'static,
{
    pub fn new(queue: AiQueueService<Q>, chapters: ChapterService<T, P, S, M>) -> Self {
        Self { queue, chapters }
    }

    /// Translates the next queued chapter; `llm` is None when no LLM is set up.
    pub async fn next(
        &self,
        llm: Option<Arc<dyn Chat>>,
        events: &QueueEvents,
    ) -> Result<QueueTurn, AppError> {
        let Some(job) = self.queue.claim().await? else {
            return Ok(QueueTurn::Idle);
        };
        if let Some(p) = self.queue.progress_of(&job).await? {
            if p.done + p.failed == 0 {
                if let Some(title) = self.queue.book_title(job.novel_id).await? {
                    (events.started)(title, p);
                }
            }
        }
        let index = self.queue.chapter_index(job.chapter_id).await?;
        // why: the queue leaves the facts the parts found to the wiki queue.
        let hooks = ChapterHooks {
            learn_in_background: false,
            learn_found_later: true,
            ..(events.begin)(&job, index)
        };
        let Some(llm) = llm else {
            return self.pause(job.id, job.novel_id, AiError::NotSet).await;
        };
        let req = job.request();
        // Already translated on its own from the reader meanwhile.
        let run = match self.chapters.is_published(&req).await? {
            true => Ok(()),
            false => self.chapters.run(llm, req, hooks).await.map(drop),
        };
        match run.map_err(AiError::from) {
            Ok(()) => self.queue.finish(job.id, None).await?,
            Err(AiError::Stopped) => {
                self.queue.set_paused(job.id).await?;
                return Ok(QueueTurn::Stopped(job.novel_id));
            }
            Err(e) if e.pauses() => return self.pause(job.id, job.novel_id, e).await,
            Err(e) => self.queue.finish(job.id, Some(&e.to_string())).await?,
        }
        // The book's queue was stopped while this chapter finished.
        let Some(p) = self.queue.progress_of(&job).await? else {
            return Ok(QueueTurn::Stopped(job.novel_id));
        };
        let finished = match p.queued + p.running {
            0 => self.queue.book_title(job.novel_id).await?,
            _ => None,
        };
        Ok(QueueTurn::Did(p, finished))
    }

    /// The LLM can't be used: the chapter and the ones after it wait with `e`.
    async fn pause(&self, id: i64, novel_id: i64, e: AiError) -> Result<QueueTurn, AppError> {
        self.queue.hold(id, &e.to_string()).await?;
        Ok(QueueTurn::Paused(novel_id, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::translate::QueueProgress;
    use crate::testing::{
        FakeAiQueueRepo, FakeBookMemory, FakePartCacheRepo, FakeTranslateSettingsRepo,
        FakeTranslationRepo, FnChat,
    };
    use std::sync::atomic::AtomicBool;
    use std::sync::Mutex;

    type Worker = QueueWorker<
        FakeAiQueueRepo,
        FakeTranslationRepo,
        FakePartCacheRepo,
        FakeTranslateSettingsRepo,
        FakeBookMemory,
    >;

    /// Book 1 has chapters 7 and 8, both queued in vi natural.
    async fn worker() -> Worker {
        let texts = FakeTranslationRepo::default()
            .with_chapters(&[7, 8])
            .with_source(7, "One", &["Lin came."])
            .with_source(8, "Two", &["Lin left."]);
        let queue = AiQueueService::new(FakeAiQueueRepo::default().with_chapters(1, &[7, 8]));
        queue.enqueue(1, 0, "vi", "natural", true).await.unwrap();
        let chapters = ChapterService::new(
            texts,
            FakePartCacheRepo::default(),
            FakeTranslateSettingsRepo::default(),
            FakeBookMemory::default(),
        );
        QueueWorker::new(queue, chapters)
    }

    fn llm(reply: Result<&'static str, fn() -> AiError>) -> Arc<dyn Chat> {
        Arc::new(FnChat::new(move |_, user| match reply {
            Ok(_) => Ok(user.to_string()),
            Err(e) => Err(e()),
        }))
    }

    fn progress(turn: QueueTurn) -> (QueueProgress, Option<String>) {
        match turn {
            QueueTurn::Did(p, title) => (p, title),
            other => panic!("not a chapter done: {other:?}"),
        }
    }

    #[tokio::test]
    async fn works_through_a_request_and_tells_when_it_starts_and_ends() {
        let w = worker().await;
        let started = Arc::new(Mutex::new(Vec::new()));
        let into = started.clone();
        let events = QueueEvents {
            started: Arc::new(move |title, _| into.lock().unwrap().push(title)),
            begin: Arc::new(|job, index| {
                assert_eq!(job.chapter_id - 7, index);
                ChapterHooks::default()
            }),
        };
        let (p, title) = progress(w.next(Some(llm(Ok(""))), &events).await.unwrap());
        assert_eq!((p.done, p.queued, title), (1, 1, None));
        let (p, title) = progress(w.next(Some(llm(Ok(""))), &events).await.unwrap());
        assert_eq!((p.done, title.as_deref()), (2, Some("Book 1")));
        assert!(matches!(
            w.next(Some(llm(Ok(""))), &events).await.unwrap(),
            QueueTurn::Idle
        ));
        assert_eq!(*started.lock().unwrap(), vec!["Book 1"]);
    }

    #[tokio::test]
    async fn without_an_llm_the_book_waits() {
        let w = worker().await;
        let turn = w.next(None, &QueueEvents::default()).await.unwrap();
        assert!(matches!(turn, QueueTurn::Paused(1, AiError::NotSet)));
        let p = &w.queue.progress(1).await.unwrap()[0];
        assert_eq!((p.paused, p.error.as_deref()), (2, Some("llm-not-set")));
    }

    #[tokio::test]
    async fn a_refused_key_pauses_and_another_error_fails_the_chapter() {
        let w = worker().await;
        let auth = llm(Err(|| AiError::Auth("401".into())));
        let turn = w.next(Some(auth), &QueueEvents::default()).await.unwrap();
        assert!(matches!(turn, QueueTurn::Paused(1, AiError::Auth(_))));
        w.queue.resume(1).await.unwrap();
        let empty = llm(Err(|| AiError::Empty));
        let (p, _) = progress(w.next(Some(empty), &QueueEvents::default()).await.unwrap());
        assert_eq!(p.failed, 1);
    }

    #[tokio::test]
    async fn a_chapter_stopped_half_way_waits_with_its_book() {
        let w = worker().await;
        let events = QueueEvents {
            begin: Arc::new(|_, _| ChapterHooks {
                stop: Some(Arc::new(AtomicBool::new(true))),
                ..Default::default()
            }),
            ..Default::default()
        };
        let turn = w.next(Some(llm(Ok(""))), &events).await.unwrap();
        assert!(matches!(turn, QueueTurn::Stopped(1)));
        assert_eq!(w.queue.progress(1).await.unwrap()[0].paused, 1);
    }
}
