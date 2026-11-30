use crate::modules::global_wiki::{GlobalEntry, GlobalFields, GlobalVector};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: where the global wiki is stored. Removed rows stay, for sync.
pub trait GlobalWikiRepo: Send + Sync {
    /// Live rows by source (case-insensitive), then lang_dest.
    fn list(&self) -> impl Future<Output = Result<Vec<GlobalEntry>, AppError>> + Send;

    /// A row, removed or not.
    fn get(&self, uid: &str) -> impl Future<Output = Result<Option<GlobalEntry>, AppError>> + Send;

    /// The row of this source and language pair, removed or not.
    fn find_uid(
        &self,
        source: &str,
        lang_source: &str,
        lang_dest: &str,
    ) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// Rewrites row `uid` and brings it back if removed; its vector is made again.
    /// False when there is no such row.
    fn update(
        &self,
        uid: &str,
        fields: &GlobalFields,
        at: i64,
    ) -> impl Future<Output = Result<bool, AppError>> + Send;

    /// Adds a row and returns its new uid.
    fn insert(
        &self,
        fields: &GlobalFields,
        at: i64,
    ) -> impl Future<Output = Result<String, AppError>> + Send;

    /// Marks the row removed.
    fn remove(&self, uid: &str, at: i64) -> impl Future<Output = Result<(), AppError>> + Send;

    /// (uid, source) of the live rows without a vector made by `model`.
    fn unvectored(
        &self,
        model: &str,
    ) -> impl Future<Output = Result<Vec<(String, String)>, AppError>> + Send;

    /// Keeps the vector of row `uid`, made by `model`.
    fn set_vector(
        &self,
        uid: &str,
        vector: &[f32],
        model: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// The live rows into `lang_dest` with a vector made by `model`, of `lang_source`
    /// (any source language when None).
    fn vectored(
        &self,
        lang_source: Option<&str>,
        lang_dest: &str,
        model: &str,
    ) -> impl Future<Output = Result<Vec<GlobalVector>, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeGlobalWikiRepo;

    fn assert_port<T: GlobalWikiRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeGlobalWikiRepo::default());
    }
}
