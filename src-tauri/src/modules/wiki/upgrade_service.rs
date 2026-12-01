use super::merge_service;
use bennovel_core::modules::wiki::WikiUpgradeService;
use bennovel_infra::modules::wiki::{
    SeaOrmChapterFactsRepo, SeaOrmTranslationRewriter, SeaOrmWikiRepo,
};
use bennovel_infra::DatabaseConnection;
use std::path::Path;

pub type AppUpgradeService = WikiUpgradeService<
    SeaOrmWikiRepo,
    SeaOrmChapterFactsRepo,
    super::SqliteNameIndex,
    SeaOrmTranslationRewriter,
>;

/// The wiki cleanups of the library file at `path` once it is migrated.
pub fn upgrade_service(db: DatabaseConnection, path: &Path) -> AppUpgradeService {
    WikiUpgradeService::new(merge_service(db, path))
}
