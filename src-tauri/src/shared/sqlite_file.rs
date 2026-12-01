//! The library file through rusqlite, for the SQLite-only adapters (sqlite-vec names,
//! backups). The schema is `migrate_library_file`'s job.

use bennovel_infra::BUSY_TIMEOUT;
use rusqlite::Connection;
use std::path::Path;

/// Builds sqlite-vec (`vec_distance_cosine`…) into every connection opened from here
/// on; it is compiled into the app, so it works on Android too.
fn load_sqlite_vec() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        #[allow(clippy::missing_transmute_annotations)]
        rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
            sqlite_vec::sqlite3_vec_init as *const (),
        )));
    });
}

/// Opens a library file with sqlite-vec, WAL and foreign keys.
pub fn open_sqlite(path: &Path) -> rusqlite::Result<Connection> {
    load_sqlite_vec();
    let conn = Connection::open(path)?;
    // Many connections write this file at once (the translation threads, the queues,
    // the commands): a writer waits for the lock, and every transaction takes the
    // write lock when it begins, since a deferred one that reads first can't wait when
    // it later writes (SQLITE_BUSY at once in WAL).
    conn.busy_timeout(BUSY_TIMEOUT)?;
    let mut conn = conn;
    conn.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_with_sqlite_vec_and_foreign_keys() {
        let path =
            crate::book::test_dir().join(format!("sqlite-file-{}.sqlite3", std::process::id()));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let conn = open_sqlite(&path).unwrap();
        let fk: bool = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert!(fk);
        conn.query_row("select vec_version()", [], |r| r.get::<_, String>(0))
            .unwrap();
    }
}
