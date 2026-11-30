use super::SqliteNameIndex;
use bennovel_core::modules::wiki::WikiRecallService;
use bennovel_infra::modules::wiki::SeaOrmWikiRepo;
use bennovel_infra::DatabaseConnection;
use std::path::Path;

/// What the wiki of the library file at `path` tells a translation of its names.
pub fn recall_service(
    db: DatabaseConnection,
    path: &Path,
) -> WikiRecallService<SeaOrmWikiRepo, SqliteNameIndex> {
    WikiRecallService::new(
        SeaOrmWikiRepo::new(db),
        SqliteNameIndex::new(path.to_path_buf()),
    )
}
