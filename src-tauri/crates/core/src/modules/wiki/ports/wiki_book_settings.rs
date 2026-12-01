use crate::shared::AppError;
use std::future::Future;

/// Outbound port: a book's wiki settings (learning on or off, the last error).
pub trait WikiBookSettings: Send + Sync {
    /// Whether translating the book updates its wiki.
    fn set_auto(
        &self,
        novel_id: i64,
        auto: bool,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Keeps (or clears) the book's last learning error.
    fn set_error(
        &self,
        novel_id: i64,
        error: Option<&str>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn assert_port<T: WikiBookSettings>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
