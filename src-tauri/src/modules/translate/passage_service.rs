use super::legacy_book_memory::LegacyBookMemory;
use bennovel_core::modules::translate::PassageService;
use bennovel_infra::modules::translate::{SeaOrmTranslateSettingsRepo, SeaOrmTranslationRepo};
use bennovel_infra::DatabaseConnection;
use std::path::Path;

/// Translating a selected passage on the library file at `path` (`db` opened on it).
pub type AppPassageService =
    PassageService<SeaOrmTranslationRepo, SeaOrmTranslateSettingsRepo, LegacyBookMemory>;

pub fn passage_service(db: DatabaseConnection, path: &Path) -> AppPassageService {
    PassageService::new(
        SeaOrmTranslationRepo::new(db.clone()),
        SeaOrmTranslateSettingsRepo::new(db),
        LegacyBookMemory::new(path),
    )
}
