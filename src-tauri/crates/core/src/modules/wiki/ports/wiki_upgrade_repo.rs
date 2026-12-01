use crate::modules::wiki::WikiEntry;
use crate::shared::AppError;
use std::collections::{BTreeMap, HashSet};
use std::future::Future;

/// Outbound port: what the one-time wiki cleanups of an upgraded library read and write
/// beyond `WikiRepo`.
pub trait WikiUpgradeRepo: Send + Sync {
    /// The books that have wiki entries.
    fn wiki_books(&self) -> impl Future<Output = Result<Vec<i64>, AppError>> + Send;

    /// Every entry of every book, removed ones too, with its book.
    fn every_entry(&self) -> impl Future<Output = Result<Vec<(i64, WikiEntry)>, AppError>> + Send;

    /// The book's chapter titles (a short paragraph right after a heading), lower case.
    fn chapter_titles(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<HashSet<String>, AppError>> + Send;

    /// Renames entry `uid`; false, and nothing written, when another row has the name.
    fn rename_entry(
        &self,
        uid: &str,
        name: &str,
        names: &BTreeMap<String, String>,
        aliases: &[String],
        at: i64,
    ) -> impl Future<Output = Result<bool, AppError>> + Send;

    /// Rewrites a relation's kind, words and note; false when unchanged or when the pair
    /// already has a relation of that kind.
    fn set_relation_words(
        &self,
        uid: &str,
        kind: &str,
        labels: &BTreeMap<String, String>,
        note: &str,
    ) -> impl Future<Output = Result<bool, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn assert_port<T: WikiUpgradeRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
