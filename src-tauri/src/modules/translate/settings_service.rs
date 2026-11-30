use bennovel_core::modules::translate::TranslateSettingsService;
use bennovel_infra::modules::translate::SeaOrmTranslateSettingsRepo;
use bennovel_infra::DatabaseConnection;

/// The translate settings use cases on a library file.
pub fn settings_service(
    db: DatabaseConnection,
) -> TranslateSettingsService<SeaOrmTranslateSettingsRepo> {
    TranslateSettingsService::new(SeaOrmTranslateSettingsRepo::new(db))
}
