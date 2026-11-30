use bennovel_core::modules::wiki::WikiMergeQueueService;
use bennovel_infra::modules::wiki::{SeaOrmChapterFactsRepo, SeaOrmMergeQueueRepo, SeaOrmWikiRepo};
use bennovel_infra::DatabaseConnection;

type AppMergeQueueService =
    WikiMergeQueueService<SeaOrmWikiRepo, SeaOrmChapterFactsRepo, SeaOrmMergeQueueRepo>;

/// The smart merge AI queue on a migrated library.
pub fn merge_queue_service(db: DatabaseConnection) -> AppMergeQueueService {
    WikiMergeQueueService::new(
        SeaOrmWikiRepo::new(db.clone()),
        SeaOrmChapterFactsRepo::new(db.clone()),
        SeaOrmMergeQueueRepo::new(db),
    )
}
