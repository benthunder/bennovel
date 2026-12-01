use bennovel_core::modules::wiki::WikiLearnService;
use bennovel_infra::modules::wiki::{SeaOrmChapterFactsRepo, SeaOrmWikiRepo};
use bennovel_infra::DatabaseConnection;

/// The wiki learning use cases on a library file.
pub fn learn_service(
    db: DatabaseConnection,
) -> WikiLearnService<SeaOrmWikiRepo, SeaOrmChapterFactsRepo> {
    WikiLearnService::new(
        SeaOrmWikiRepo::new(db.clone()),
        SeaOrmChapterFactsRepo::new(db),
    )
}
