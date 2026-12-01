use super::chapter_service::{chapter_service, AppChapterService};
use super::queue_service::queue_service;
use bennovel_core::modules::translate::QueueWorker;
use bennovel_infra::modules::translate::{
    SeaOrmAiQueueRepo, SeaOrmPartCacheRepo, SeaOrmTranslateSettingsRepo, SeaOrmTranslationRepo,
};
use bennovel_infra::DatabaseConnection;
use std::path::Path;

/// The AI queue's worker on the library file at `path` (`db` opened on it).
pub type AppQueueWorker = QueueWorker<
    SeaOrmAiQueueRepo,
    SeaOrmTranslationRepo,
    SeaOrmPartCacheRepo,
    SeaOrmTranslateSettingsRepo,
    super::legacy_book_memory::LegacyBookMemory,
>;

pub fn queue_worker(db: DatabaseConnection, path: &Path) -> AppQueueWorker {
    let chapters: AppChapterService = chapter_service(db.clone(), path);
    QueueWorker::new(queue_service(db), chapters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{book, published};
    use bennovel_core::ai_kit::Chat;
    use bennovel_core::modules::translate::{ChapterHooks, QueueEvents, QueueTurn};
    use bennovel_core::testing::FakeTranslator;
    use std::sync::{Arc, Mutex};

    #[test]
    fn the_worker_translates_the_next_chapter_through_the_app_adapters() {
        let (conn, novel) = book("queue-worker");
        let path = Path::new(conn.path().unwrap());
        crate::shared::block_on_library(path, |db| async move {
            queue_service(db)
                .enqueue(novel, 1, "vi", "natural", false)
                .await
        })
        .unwrap();
        let llm: Arc<dyn Chat> = Arc::new(FakeTranslator::new("en"));
        let seen: Arc<Mutex<Vec<i64>>> = Arc::default();
        let log = seen.clone();
        let events = QueueEvents {
            begin: Arc::new(move |_, index| {
                log.lock().unwrap().push(index);
                ChapterHooks::default()
            }),
            ..Default::default()
        };
        let turn = crate::shared::block_on_library(path, |db| async move {
            queue_worker(db, path).next(Some(llm), &events).await
        })
        .unwrap();
        let QueueTurn::Did(p, finished) = turn else {
            panic!("not done: {turn:?}");
        };
        assert_eq!((p.done, finished.is_some()), (1, true));
        assert_eq!(*seen.lock().unwrap(), vec![1]);
        assert!(published(&conn, 11, "vi", "natural").unwrap().is_some());
    }
}
