use super::legacy_book_memory::LegacyBookMemory;
use bennovel_core::modules::translate::ChapterService;
use bennovel_infra::modules::translate::{
    SeaOrmPartCacheRepo, SeaOrmTranslateSettingsRepo, SeaOrmTranslationRepo,
};
use bennovel_infra::DatabaseConnection;
use std::path::Path;

/// The chapter translation on the library file at `path` (`db` opened on it).
pub(crate) type AppChapterService = ChapterService<
    SeaOrmTranslationRepo,
    SeaOrmPartCacheRepo,
    SeaOrmTranslateSettingsRepo,
    LegacyBookMemory,
>;

pub fn chapter_service(db: DatabaseConnection, path: &Path) -> AppChapterService {
    ChapterService::new(
        SeaOrmTranslationRepo::new(db.clone()),
        SeaOrmPartCacheRepo::new(db.clone()),
        SeaOrmTranslateSettingsRepo::new(db),
        LegacyBookMemory::new(path),
    )
}
