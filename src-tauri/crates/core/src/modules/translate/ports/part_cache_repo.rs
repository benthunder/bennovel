use super::super::ChapterVersion;
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the replies kept for a chapter's parts while it is translated, so a
/// chapter carried on later does not ask them again.
pub trait PartCacheRepo: Send + Sync {
    /// The reply kept for `part` (the part's key).
    fn part(
        &self,
        at: &ChapterVersion,
        part: &str,
    ) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// Keeps (or replaces) the reply of `part`.
    fn put_part(
        &self,
        at: &ChapterVersion,
        part: &str,
        reply: &str,
        now: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// The chapter is saved: its parts are not needed any more.
    fn clear_parts(&self, at: &ChapterVersion)
        -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakePartCacheRepo;

    fn assert_port<T: PartCacheRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakePartCacheRepo::default());
    }
}
