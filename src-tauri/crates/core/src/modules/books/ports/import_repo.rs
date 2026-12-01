use crate::modules::books::{ImportChapter, NewBook};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: a book written into the library while it is imported. Each call is
/// a short write of its own, so the library stays writable while the file is read.
pub trait ImportRepo: Send + Sync {
    /// Adds the book (out of the library list until `finish`); returns its id.
    fn start(&self, book: &NewBook) -> impl Future<Output = Result<i64, AppError>> + Send;

    /// Adds a batch of chapters in the book's language `lang`, at once.
    fn add_chapters(
        &self,
        novel_id: i64,
        lang: &str,
        chapters: &[ImportChapter],
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Puts the book in the library: its title row.
    fn finish(
        &self,
        novel_id: i64,
        lang: &str,
        title: &str,
        description: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Removes what a failed import wrote.
    fn discard(&self, novel_id: i64) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeImportRepo;

    fn assert_port<T: ImportRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeImportRepo::default());
    }
}
