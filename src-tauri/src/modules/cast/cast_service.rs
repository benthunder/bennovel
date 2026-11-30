use bennovel_core::modules::cast::CastService;
use bennovel_infra::modules::cast::SeaOrmCastRepo;
use bennovel_infra::DatabaseConnection;

/// The cast kept on a library file.
pub fn cast_service(db: DatabaseConnection) -> CastService<SeaOrmCastRepo> {
    CastService::new(SeaOrmCastRepo::new(db))
}
