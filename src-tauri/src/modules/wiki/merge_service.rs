use super::{SqliteNameIndex, SqliteTranslationRewriter};
use bennovel_core::modules::wiki::WikiMergeService;
use bennovel_infra::modules::wiki::{SeaOrmChapterFactsRepo, SeaOrmWikiRepo};
use bennovel_infra::DatabaseConnection;
use std::path::Path;

pub type AppMergeService = WikiMergeService<
    SeaOrmWikiRepo,
    SeaOrmChapterFactsRepo,
    SqliteNameIndex,
    SqliteTranslationRewriter,
>;

/// Merging the wiki entries of the library file at `path`.
pub fn merge_service(db: DatabaseConnection, path: &Path) -> AppMergeService {
    WikiMergeService::new(
        SeaOrmWikiRepo::new(db.clone()),
        SeaOrmChapterFactsRepo::new(db),
        SqliteNameIndex::new(path.to_path_buf()),
        SqliteTranslationRewriter::new(path.to_path_buf()),
    )
}
