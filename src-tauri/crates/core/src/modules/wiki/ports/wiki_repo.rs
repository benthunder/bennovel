use crate::modules::wiki::{WikiEntry, WikiNote, WikiRelation};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: where book wikis are stored. Removed rows stay, for sync.
pub trait WikiRepo: Send + Sync {
    /// Live entries by kind, then name.
    fn entries(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<WikiEntry>, AppError>> + Send;

    /// Live relations between live entries, oldest first.
    fn relations(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<WikiRelation>, AppError>> + Send;

    /// (translating updates the wiki, the last learning error); on, without one, when unset.
    fn state(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<(bool, Option<String>), AppError>> + Send;

    /// The book's notes by chapter.
    fn notes(&self, novel_id: i64) -> impl Future<Output = Result<Vec<WikiNote>, AppError>> + Send;

    /// Removes the live ones of `uids` and their relations, all or none; returns how many.
    fn remove_entries(
        &self,
        uids: &[String],
        at: i64,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    fn remove_relation(
        &self,
        uid: &str,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn assert_port<T: WikiRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
