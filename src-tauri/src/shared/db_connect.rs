use super::AppError;
use crate::library::db;
use sea_orm::sqlx::sqlite::SqliteJournalMode;
use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use std::path::Path;

/// Opens a library file with SeaORM, migrated and set up like the legacy connections.
pub async fn connect(path: &Path) -> Result<DatabaseConnection, AppError> {
    // why: the schema is still owned by the legacy rusqlite migrations (db::open).
    let file = path.to_path_buf();
    tokio::task::spawn_blocking(move || db::open(&file).map(drop))
        .await
        .map_err(|e| AppError::Other(e.to_string()))??;
    let file = path.to_path_buf();
    let mut opts = ConnectOptions::new("sqlite:library.sqlite3");
    opts.max_connections(4)
        .min_connections(0)
        .sqlx_logging(false)
        .map_sqlx_sqlite_opts(move |o| {
            o.filename(&file)
                .busy_timeout(db::BUSY_TIMEOUT)
                .journal_mode(SqliteJournalMode::Wal)
                .foreign_keys(true)
        });
    Ok(Database::connect(opts).await?)
}

#[cfg(test)]
mod tests {
    use crate::ai_kit::testing::test_db;
    use sea_orm::{ConnectionTrait, Statement};

    #[tokio::test]
    async fn sets_up_wal_and_foreign_keys() {
        let db = test_db().await;
        let pragma = |sql: &'static str| {
            let db = &db;
            async move {
                let stmt = Statement::from_string(db.get_database_backend(), sql);
                let row = db.query_one_raw(stmt).await.unwrap().unwrap();
                row.try_get_by_index::<String>(0)
                    .or_else(|_| row.try_get_by_index::<i64>(0).map(|n| n.to_string()))
                    .unwrap()
            }
        };
        assert_eq!(pragma("pragma journal_mode").await, "wal");
        assert_eq!(pragma("pragma foreign_keys").await, "1");
    }
}
