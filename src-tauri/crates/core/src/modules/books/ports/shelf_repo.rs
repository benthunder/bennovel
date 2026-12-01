use crate::modules::books::{Picture, StoredBook};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: library books read back for the reader.
pub trait ShelfRepo: Send + Sync {
    /// The book with its chapters in order; None when it is not in the library.
    fn stored(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Option<StoredBook>, AppError>> + Send;

    /// Keeps a chapter's first and last page.
    fn set_pages(
        &self,
        chapter_id: i64,
        pages: [u32; 2],
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// A chapter's text in `lang`: the original first, else the newest human or
    /// published AI text.
    fn chapter_text(
        &self,
        chapter_id: i64,
        lang: &str,
    ) -> impl Future<Output = Result<Vec<String>, AppError>> + Send;

    /// Picture `key` of a book (its cover too).
    fn picture(
        &self,
        novel_id: i64,
        key: &str,
    ) -> impl Future<Output = Result<Option<Picture>, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeShelfRepo;

    fn assert_port<T: ShelfRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeShelfRepo::default());
    }
}
