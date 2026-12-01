use super::{SqlStep, LEGACY_NAMES, LEGACY_SQL};
use sea_orm_migration::prelude::*;

/// Every migration of the library file, oldest first.
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        LEGACY_NAMES
            .iter()
            .zip(LEGACY_SQL)
            .map(|(name, sql)| Box::new(SqlStep { name, sql }) as Box<dyn MigrationTrait>)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm_migration::sea_orm::{ConnectionTrait, Database, Statement};

    #[tokio::test]
    async fn builds_the_whole_schema_on_a_new_file() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        Migrator::up(&db, None).await.unwrap();
        let row = db
            .query_one_raw(Statement::from_string(
                db.get_database_backend(),
                "select count(*) from sqlite_master where type = 'table' and name in
                 ('novels', 'chapters', 'segments', 'wiki_entries', 'ai_jobs', 'sync_state')",
            ))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.try_get_by_index::<i64>(0).unwrap(), 6);
        assert_eq!(
            Migrator::get_pending_migrations(&db).await.unwrap().len(),
            0
        );
    }
}
