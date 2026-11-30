use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the table the translator finds a book's wiki names in.
pub trait NameIndex: Send + Sync {
    /// Rebuilds book `novel_id`'s names for `lang` from its live entries.
    fn reindex(
        &self,
        novel_id: i64,
        lang: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeNameIndex;

    fn assert_port<T: NameIndex>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeNameIndex::default());
    }
}
