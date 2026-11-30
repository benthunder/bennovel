use crate::shared::connect;
use sea_orm::DatabaseConnection;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A fresh, fully migrated library file of its own for each call.
pub async fn test_db() -> DatabaseConnection {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = crate::book::test_dir().join(format!("seaorm-{}-{n}.sqlite3", std::process::id()));
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
    }
    connect(&path).await.expect("test db")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{ConnectionTrait, Statement};

    #[tokio::test]
    async fn opens_a_migrated_library() {
        let db = test_db().await;
        let row = db
            .query_one_raw(Statement::from_string(
                db.get_database_backend(),
                "select count(*) as n from languages",
            ))
            .await
            .unwrap()
            .unwrap();
        assert!(row.try_get::<i64>("", "n").unwrap() > 0);
    }
}
