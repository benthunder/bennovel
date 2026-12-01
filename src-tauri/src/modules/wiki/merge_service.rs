use super::SqliteNameIndex;
use bennovel_core::modules::wiki::WikiMergeService;
use bennovel_infra::modules::wiki::{
    SeaOrmChapterFactsRepo, SeaOrmTranslationRewriter, SeaOrmWikiRepo,
};
use bennovel_infra::DatabaseConnection;
use std::path::Path;

pub type AppMergeService = WikiMergeService<
    SeaOrmWikiRepo,
    SeaOrmChapterFactsRepo,
    SqliteNameIndex,
    SeaOrmTranslationRewriter,
>;

/// Merging the wiki entries of the library file at `path`.
pub fn merge_service(db: DatabaseConnection, path: &Path) -> AppMergeService {
    WikiMergeService::new(
        SeaOrmWikiRepo::new(db.clone()),
        SeaOrmChapterFactsRepo::new(db.clone()),
        SqliteNameIndex::new(path.to_path_buf()),
        SeaOrmTranslationRewriter::new(db),
    )
}
