use bennovel_core::modules::wiki::WikiRecallService;
use bennovel_infra::modules::wiki::SeaOrmWikiRepo;
use bennovel_infra::DatabaseConnection;

/// What a library file's wiki tells a translation of the names in its text.
pub fn recall_service(db: DatabaseConnection) -> WikiRecallService<SeaOrmWikiRepo> {
    WikiRecallService::new(SeaOrmWikiRepo::new(db))
}
