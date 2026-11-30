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
