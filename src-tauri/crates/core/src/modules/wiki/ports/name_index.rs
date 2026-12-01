use crate::modules::wiki::{NearName, NearRelation};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the vector table the translator finds a book's wiki names (and
/// relations) in.
pub trait NameIndex: Send + Sync {
    /// Rebuilds book `novel_id`'s names for `lang` from its live entries, and gives
    /// the names and relations without a vector one. Returns the names given one.
    fn reindex(
        &self,
        novel_id: i64,
        lang: &str,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// For each of `phrases`, the nearest name of the book's table in `lang` with its
    /// cosine distance; None when the table has no vector to compare.
    fn nearest(
        &self,
        novel_id: i64,
        lang: &str,
        phrases: &[String],
    ) -> impl Future<Output = Result<Vec<Option<(NearName, f32)>>, AppError>> + Send;

    /// The book's relations nearest `query`, the nearest first, with their distance.
    fn near_relations(
        &self,
        novel_id: i64,
        query: &str,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<(NearRelation, f32)>, AppError>> + Send;

    /// Pairs of entries (uid, uid, distance) of the same kind, source language and
    /// ladder whose names in `lang` are closer than `max`, the nearest first.
    fn close_pairs(
        &self,
        novel_id: i64,
        lang: &str,
        max: f32,
    ) -> impl Future<Output = Result<Vec<(String, String, f32)>, AppError>> + Send;

    /// Points the names of entry `from` at entry `into`, in every language.
    fn move_entry(
        &self,
        from: &str,
        into: &str,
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
