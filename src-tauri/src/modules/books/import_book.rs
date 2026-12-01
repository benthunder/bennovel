use super::BookImportSource;
use crate::book::{BookFormat, BookSource};
use crate::shared::block_on_library;
use bennovel_core::modules::books::ImportService;
use bennovel_core::shared::AppError;
use bennovel_infra::modules::books::SeaOrmImportRepo;
use std::path::Path;

/// Copies an opened book file into the library at `db_file` (`ImportService`);
/// `on_progress(done, total)` follows each chapter. Returns the new book's id.
pub fn import_book(
    db_file: &Path,
    format: BookFormat,
    source: &mut dyn BookSource,
    file_name: &str,
    mut on_progress: impl FnMut(usize, usize) + Send,
) -> Result<i64, AppError> {
    let format = serde_json::to_value(format)
        .ok()
        .and_then(|v| v.as_str().map(String::from));
    let mut source = BookImportSource(source);
    block_on_library(db_file, |db| async move {
        ImportService::new(SeaOrmImportRepo::new(db))
            .import(&mut source, format, file_name, &mut on_progress)
            .await
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{book, ScannedBook};

    #[test]
    fn imports_into_the_library_file() {
        let (conn, _) = book("import-book");
        let path = Path::new(conn.path().unwrap());
        let mut seen = Vec::new();
        let id = import_book(
            path,
            BookFormat::Pdf,
            &mut ScannedBook,
            "sach.pdf",
            |d, t| seen.push((d, t)),
        )
        .unwrap();
        assert_eq!(seen, vec![(1, 2), (2, 2)]);
        let (format, name): (String, String) = conn
            .query_row(
                "select source_format, source_name from novels where id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((format.as_str(), name.as_str()), ("pdf", "sach.pdf"));
    }
}
