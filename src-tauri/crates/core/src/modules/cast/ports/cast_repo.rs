use super::super::{CastAddress, CastPair, CastPerson};
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the cast kept on this device. A row is written only when its chapter
/// is not before the one that wrote it last; an empty word keeps the one saved.
pub trait CastRepo: Send + Sync {
    /// The chapter's number in its book.
    fn chapter_number(
        &self,
        chapter_id: i64,
    ) -> impl Future<Output = Result<Option<i64>, AppError>> + Send;

    /// Returns the rows written (0 or 1).
    fn keep_person(
        &self,
        novel_id: i64,
        person: &CastPerson,
        chapter: Option<i64>,
        now: i64,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// The raw words with `lang` None, else the words of the translation into `lang`
    /// (no tone). Returns the rows written (0 or 1).
    fn keep_address(
        &self,
        novel_id: i64,
        lang: Option<&str>,
        address: &CastAddress,
        chapter: Option<i64>,
        now: i64,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// The book's people with a gender or an age, by name.
    fn people(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<CastPerson>, AppError>> + Send;

    /// The book's raw pairs, by speaker and listener, with the words of `lang`.
    fn pairs(
        &self,
        novel_id: i64,
        lang: &str,
    ) -> impl Future<Output = Result<Vec<CastPair>, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeCastRepo;

    fn assert_port<T: CastRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeCastRepo::default());
    }
}
