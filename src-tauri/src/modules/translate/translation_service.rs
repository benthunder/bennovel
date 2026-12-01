use bennovel_core::modules::translate::TranslationService;
use bennovel_infra::modules::translate::SeaOrmTranslationRepo;
use bennovel_infra::DatabaseConnection;

/// Reading the AI texts saved on a library file.
pub fn translation_service(db: DatabaseConnection) -> TranslationService<SeaOrmTranslationRepo> {
    TranslationService::new(SeaOrmTranslationRepo::new(db))
}
