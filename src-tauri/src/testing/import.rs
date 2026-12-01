use crate::modules::books::import_book;
use bennovel_book_files::{BookFormat, BookSource};
use rusqlite::Connection;
use std::path::Path;

/// Imports `source` into the library `conn` is open on; returns the new book's id.
pub fn import(
    conn: &Connection,
    format: BookFormat,
    source: &mut dyn BookSource,
    name: &str,
) -> i64 {
    let path = Path::new(conn.path().expect("a library file"));
    import_book(path, format, source, name, |_, _| {}).expect("import")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{book, ScannedBook};

    #[test]
    fn gives_the_new_books_id() {
        let (conn, first) = book("testing-import");
        assert!(import(&conn, BookFormat::Pdf, &mut ScannedBook, "a.pdf") > first);
    }
}
