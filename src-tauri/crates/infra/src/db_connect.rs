use crate::db_err;
use bennovel_core::shared::AppError;
use sea_orm::sqlx::sqlite::SqliteJournalMode;
use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use std::path::Path;
use std::time::Duration;

/// How long a connection waits for another one's write lock.
pub const BUSY_TIMEOUT: Duration = Duration::from_secs(60);

/// Opens a library file (created if missing) with WAL and foreign keys. The schema is
/// the caller's job (the app migrates the file before this).
pub async fn connect(path: &Path) -> Result<DatabaseConnection, AppError> {
    connect_with(path, 4).await
}

/// `connect` with one connection: what migrating a file needs (its pragmas hold for
/// the connection that set them).
pub async fn connect_single(path: &Path) -> Result<DatabaseConnection, AppError> {
    connect_with(path, 1).await
}

async fn connect_with(path: &Path, max: u32) -> Result<DatabaseConnection, AppError> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let file = path.to_path_buf();
    let mut opts = ConnectOptions::new("sqlite:library.sqlite3");
    opts.max_connections(max)
        .min_connections(0)
        .sqlx_logging(false)
        .map_sqlx_sqlite_opts(move |o| {
            o.filename(&file)
                .create_if_missing(true)
                .busy_timeout(BUSY_TIMEOUT)
                .journal_mode(SqliteJournalMode::Wal)
                .foreign_keys(true)
        });
    Database::connect(opts).await.map_err(db_err)
}

#[cfg(test)]
mod tests {
    use crate::testing::test_db;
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
