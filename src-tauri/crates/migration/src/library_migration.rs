//! Brings a library file up to this app's schema. Files from apps before SeaORM record
//! their steps in `PRAGMA user_version` only: those steps are marked as applied first,
//! and `user_version` keeps counting the steps afterwards (backups compare it).

use super::schema_effects::effects;
use super::{Migrator, LEGACY_NAMES, LEGACY_SQL};
use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ConnectionTrait, DatabaseConnection, Statement, Value};

/// Runs every pending migration on `db`; returns how many steps the file had before.
/// `db` must hold a single connection: foreign keys are off on it while tables are
/// rebuilt, and one migration at a time must run per file.
pub async fn migrate_library(db: &DatabaseConnection) -> Result<usize, DbErr> {
    let total = Migrator::migrations().len();
    let legacy = user_version(db).await?;
    if legacy > total {
        // A newer app's file: left as it is.
        return Ok(legacy);
    }
    adopt_legacy(db, legacy).await?;
    let from = Migrator::get_applied_migrations(db).await?.len();
    if from < total {
        // Some steps rebuild a table; with foreign keys on, dropping the old one would
        // delete the rows that point at it.
        db.execute_unprepared("pragma foreign_keys = off").await?;
        let result = Migrator::up(db, None).await;
        db.execute_unprepared("pragma foreign_keys = on").await?;
        result?;
    }
    db.execute_unprepared(&format!("pragma user_version = {total}"))
        .await?;
    Ok(from)
}

async fn query_i64(db: &DatabaseConnection, sql: &str, values: Vec<Value>) -> Result<i64, DbErr> {
    let stmt = Statement::from_sql_and_values(db.get_database_backend(), sql, values);
    let row = db.query_one_raw(stmt).await?;
    Ok(row.map(|r| r.try_get_by_index(0)).transpose()?.unwrap_or(0))
}

async fn user_version(db: &DatabaseConnection) -> Result<usize, DbErr> {
    Ok(query_i64(db, "pragma user_version", vec![]).await? as usize)
}

/// Marks the steps a pre-SeaORM file ran as applied. A file whose `user_version` went
/// back below the tables it has (two connections migrating at once, in an older app)
/// goes on from what it really has.
async fn adopt_legacy(db: &DatabaseConnection, legacy: usize) -> Result<(), DbErr> {
    let tracked = query_i64(
        db,
        "select count(*) from sqlite_master where type = 'table' and name = 'seaql_migrations'",
        vec![],
    )
    .await?;
    if tracked > 0 {
        return Ok(());
    }
    Migrator::install(db).await?;
    let done = legacy.max(effective(db).await?);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    for name in &LEGACY_NAMES[..done] {
        let stmt = Statement::from_sql_and_values(
            db.get_database_backend(),
            "insert into seaql_migrations (version, applied_at) values (?, ?)",
            vec![(*name).into(), now.into()],
        );
        db.execute_raw(stmt).await?;
    }
    Ok(())
}

/// The last legacy step all of whose tables, indexes and columns are there (0 for a
/// new file).
async fn effective(db: &DatabaseConnection) -> Result<usize, DbErr> {
    let mut real = 0;
    for (i, sql) in LEGACY_SQL.iter().enumerate() {
        let seen = effects(sql);
        if seen.is_empty() {
            continue;
        }
        let mut all = true;
        for (table, column) in &seen {
            let n = match column {
                None => {
                    let sql = "select count(*) from sqlite_master where name = ?";
                    query_i64(db, sql, vec![table.clone().into()]).await?
                }
                Some(c) => {
                    let sql = "select count(*) from pragma_table_info(?) where name = ?";
                    query_i64(db, sql, vec![table.clone().into(), c.clone().into()]).await?
                }
            };
            if n == 0 {
                all = false;
                break;
            }
        }
        if all {
            real = i + 1;
        }
    }
    Ok(real)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm_migration::sea_orm::{ConnectOptions, Database};

    async fn memory() -> DatabaseConnection {
        let mut opts = ConnectOptions::new("sqlite::memory:");
        opts.max_connections(1).sqlx_logging(false);
        Database::connect(opts).await.unwrap()
    }

    async fn run_legacy(db: &DatabaseConnection, steps: usize) {
        for sql in &LEGACY_SQL[..steps] {
            db.execute_unprepared(sql).await.unwrap();
        }
        db.execute_unprepared(&format!("pragma user_version = {steps}"))
            .await
            .unwrap();
    }

    async fn count(db: &DatabaseConnection, sql: &str) -> i64 {
        query_i64(db, sql, vec![]).await.unwrap()
    }

    #[tokio::test]
    async fn a_new_file_gets_every_step() {
        let db = memory().await;
        assert_eq!(migrate_library(&db).await.unwrap(), 0);
        assert_eq!(user_version(&db).await.unwrap(), LEGACY_SQL.len());
        // Run again: nothing pending.
        assert_eq!(migrate_library(&db).await.unwrap(), LEGACY_SQL.len());
    }

    #[tokio::test]
    async fn an_older_app_file_goes_on_from_its_version_and_keeps_its_rows() {
        let db = memory().await;
        db.execute_unprepared("pragma foreign_keys = on")
            .await
            .unwrap();
        run_legacy(&db, 9).await;
        db.execute_unprepared(
            "insert into authors (id, slug, name) values (1, 'a', 'A');
             insert into novels (id, slug, author_id, original_lang, book_key) values (1, 'n', 1, 'zh', 'k');
             insert into wiki_entries (id, uid, novel_id, kind, name, names, summary, updated_at) values
               (1, 'a', 1, 'character', '林动', '{\"vi\":\"Lâm Động\"}', 'Nhân vật chính.', 1),
               (2, 'b', 1, 'place', '炎城', '{}', 'A city.', 1);
             insert into wiki_relations (uid, novel_id, from_uid, to_uid, kind, updated_at)
               values ('r', 1, 'a', 'b', 'sống ở', 1);",
        )
        .await
        .unwrap();
        assert_eq!(migrate_library(&db).await.unwrap(), 9);
        assert_eq!(count(&db, "select count(*) from wiki_entries").await, 2);
        assert_eq!(count(&db, "select count(*) from wiki_relations").await, 1);
        assert_eq!(count(&db, "pragma foreign_keys").await, 1);
        assert_eq!(
            count(&db, "select count(*) from seaql_migrations").await as usize,
            LEGACY_SQL.len()
        );
    }

    #[tokio::test]
    async fn a_file_whose_version_went_back_goes_on_from_the_tables_it_has() {
        let db = memory().await;
        run_legacy(&db, LEGACY_SQL.len()).await;
        // As the race in older apps left it: every step's tables, the version of the 6th.
        db.execute_unprepared("pragma user_version = 6")
            .await
            .unwrap();
        // The last step only cleans data (no table), so it runs again.
        assert_eq!(migrate_library(&db).await.unwrap(), LEGACY_SQL.len() - 1);
        assert_eq!(user_version(&db).await.unwrap(), LEGACY_SQL.len());
    }

    #[tokio::test]
    async fn a_newer_app_file_is_left_as_it_is() {
        let db = memory().await;
        let newer = LEGACY_SQL.len() + 1;
        db.execute_unprepared(&format!("pragma user_version = {newer}"))
            .await
            .unwrap();
        assert_eq!(migrate_library(&db).await.unwrap(), newer);
        assert_eq!(
            count(
                &db,
                "select count(*) from sqlite_master where name = 'novels'"
            )
            .await,
            0
        );
    }
}
