use crate::shared::AppError;
use std::future::Future;

/// Outbound port: what merging two wiki entries moves, and the suggestions set aside.
pub trait WikiMergeStore: Send + Sync {
    /// Moves `from`'s live relations onto `into`; those linking the two, or that `into`
    /// already has, are removed instead.
    fn move_relations(
        &self,
        from: &str,
        into: &str,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Moves `from`'s notes onto `into`, where `into` has none for that chapter.
    fn move_notes(
        &self,
        from: &str,
        into: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Records a merge suggestion set aside (`skip_key`); once is enough.
    fn add_skip(
        &self,
        novel_id: i64,
        key: &str,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn assert_port<T: WikiMergeStore>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
