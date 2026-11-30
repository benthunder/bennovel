use crate::shared::AppError;
use std::collections::HashMap;
use std::future::Future;

/// Outbound port: the store built from the app's genre term files.
pub trait GenreTermsStore: Send + Sync {
    /// (term, name) into `lang` of `genre` then of `fallback`, each by term; a term may
    /// come twice (the first wins).
    fn terms(
        &self,
        genre: &str,
        fallback: &str,
        lang: &str,
    ) -> impl Future<Output = Result<Vec<(String, String)>, AppError>> + Send;

    /// The organisation endings as (vi, en, zh, ko, ja, meaning), in file order.
    fn org_suffixes(&self) -> impl Future<Output = Result<Vec<[String; 6]>, AppError>> + Send;

    /// The vector of each Latin-script term.
    fn vectors(&self) -> impl Future<Output = Result<HashMap<String, Vec<f32>>, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeGenreTermsStore;

    fn assert_port<T: GenreTermsStore>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeGenreTermsStore::default());
    }
}
