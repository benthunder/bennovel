use crate::modules::books::{BookEdit, LibraryBook};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: where library books are stored.
pub trait BooksRepo: Send + Sync {
    /// Most recently read (or imported) first.
    fn list(&self) -> impl Future<Output = Result<Vec<LibraryBook>, AppError>> + Send;

    fn get(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Option<LibraryBook>, AppError>> + Send;

    /// Records chapter `number` (1-based) and `progress`; nothing when the chapter is missing.
    fn save_progress(
        &self,
        novel_id: i64,
        number: i64,
        progress: f64,
        at: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Applies `edit` in one transaction and drops authors left without books.
    fn update_details(
        &self,
        novel_id: i64,
        edit: &BookEdit,
        at: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Removes the book (chapters, pictures, history, rule lists), leaves a tombstone for
    /// sync and drops authors left without books.
    fn delete(
        &self,
        novel_id: i64,
        deleted_at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeBooksRepo;

    fn assert_port<T: BooksRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeBooksRepo::default());
    }
}
