use rusqlite::Connection;
use std::path::Path;

/// The library file at `path` (created if missing), brought up to date, through rusqlite.
pub fn library_conn(path: &Path) -> Connection {
    crate::shared::block_on(|| crate::shared::migrate_library_file(path)).unwrap();
    crate::shared::open_sqlite(path).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_a_migrated_library() {
        let path = bennovel_book_files::testing::test_dir()
            .join(format!("library-conn-{}.sqlite3", std::process::id()));
        let conn = library_conn(&path);
        let n: i64 = conn
            .query_row("select count(*) from novels", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
}
