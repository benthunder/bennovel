use crate::modules::wiki::upgrade_service;
use bennovel_core::shared::AppError;
use bennovel_infra::{connect, connect_single};
use bennovel_migration::migrate_library;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Files brought up to this app's schema by this process, each with the step count it
/// had before while its wiki cleanups are still to run.
static MIGRATED: Mutex<Option<HashMap<PathBuf, Option<usize>>>> = Mutex::new(None);

/// One migration at a time in this process: the app opens the library file from many
/// tasks at once (the queues, the commands).
static MIGRATING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn with_migrated<T>(f: impl FnOnce(&mut HashMap<PathBuf, Option<usize>>) -> T) -> T {
    let mut map = MIGRATED.lock().unwrap_or_else(|e| e.into_inner());
    f(map.get_or_insert_with(HashMap::new))
}

/// Brings a library file (created if missing) up to this app's schema, once per process.
/// The wiki cleanups it may need are left to `migrate_library_file`.
pub async fn migrate_schema(path: &Path) -> Result<(), AppError> {
    if with_migrated(|m| m.contains_key(path)) {
        return Ok(());
    }
    let _one = MIGRATING.lock().await;
    if with_migrated(|m| m.contains_key(path)) {
        return Ok(());
    }
    let from = migrate_now(path).await?;
    with_migrated(|m| m.insert(path.to_path_buf(), Some(from)));
    Ok(())
}

/// Migrates the file at `path`; returns the step count it had before.
async fn migrate_now(path: &Path) -> Result<usize, AppError> {
    let single = connect_single(path).await?;
    let from = migrate_library(&single)
        .await
        .map_err(|e| AppError::Db(e.to_string()));
    let _ = single.close().await;
    from
}

/// Brings a copy of a library (a backup being restored) up to date, wiki included;
/// nothing is remembered about its path.
pub async fn migrate_copy(path: &Path) -> Result<(), AppError> {
    let from = migrate_now(path).await?;
    upgrade_service(connect(path).await?, path)
        .after_migration(from)
        .await
}

/// `migrate_schema`, then the cleanups of what older versions left in the file's wiki.
pub async fn migrate_library_file(path: &Path) -> Result<(), AppError> {
    migrate_schema(path).await?;
    let pending = with_migrated(|m| m.get_mut(path).and_then(Option::take));
    let Some(from) = pending else {
        return Ok(());
    };
    upgrade_service(connect(path).await?, path)
        .after_migration(from)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn many_tasks_opening_a_new_library_migrate_it_once() {
        let path = bennovel_book_files::testing::test_dir()
            .join(format!("migrate-race-{}", std::process::id()))
            .join("lib.sqlite3");
        let _ = std::fs::remove_file(&path);
        let runs: Vec<_> = (0..6)
            .map(|_| {
                let path = path.clone();
                tokio::spawn(async move { migrate_library_file(&path).await })
            })
            .collect();
        for run in runs {
            run.await.unwrap().unwrap();
        }
        let conn = crate::shared::open_sqlite(&path).unwrap();
        let v: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v as usize, bennovel_migration::LEGACY_SQL.len());
    }
}
