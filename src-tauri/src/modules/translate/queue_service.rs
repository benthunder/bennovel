use bennovel_core::modules::translate::AiQueueService;
use bennovel_infra::modules::translate::SeaOrmAiQueueRepo;
use bennovel_infra::DatabaseConnection;

/// The AI translation queue on a library file.
pub type AppQueueService = AiQueueService<SeaOrmAiQueueRepo>;

pub fn queue_service(db: DatabaseConnection) -> AppQueueService {
    AiQueueService::new(SeaOrmAiQueueRepo::new(db))
}
