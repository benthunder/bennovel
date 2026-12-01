use bennovel_core::modules::global_wiki::GlobalWikiService;
use bennovel_infra::modules::global_wiki::SeaOrmGlobalWikiRepo;
use bennovel_infra::DatabaseConnection;

/// The user's global wiki on a library file.
pub fn global_wiki_service(db: DatabaseConnection) -> GlobalWikiService<SeaOrmGlobalWikiRepo> {
    GlobalWikiService::new(SeaOrmGlobalWikiRepo::new(db))
}
