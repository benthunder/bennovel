//! The library file's schema as SeaORM migrations. Each step is a SQL script in `sql/`;
//! never edit one that shipped, add a new step instead.

mod data_step;
mod legacy_names;
mod legacy_sql;
mod library_migration;
mod migrator;
mod schema_effects;
mod sql_step;

pub use data_step::DataStep;
pub use legacy_names::LEGACY_NAMES;
pub use legacy_sql::LEGACY_SQL;
pub use library_migration::migrate_library;
pub use migrator::Migrator;
pub use sea_orm_migration::MigratorTrait;
pub use sql_step::SqlStep;

/// How many steps this app's schema has (`PRAGMA user_version` of a migrated file).
pub fn schema_version() -> usize {
    LEGACY_SQL.len()
}
