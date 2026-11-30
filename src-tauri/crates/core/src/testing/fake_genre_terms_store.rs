use crate::modules::genre_terms::{GenreData, GenreTermsStore};
use crate::shared::AppError;
use std::collections::HashMap;

/// In-memory `GenreTermsStore`; Latin-script terms get their vectors.
#[derive(Default)]
pub struct FakeGenreTermsStore {
    /// (genre, term, lang, value).
    terms: Vec<(String, String, String, String)>,
    suffixes: Vec<[String; 6]>,
}

impl FakeGenreTermsStore {
    pub fn with_term(mut self, genre: &str, term: &str, lang: &str, value: &str) -> Self {
        self.terms
            .push((genre.into(), term.into(), lang.into(), value.into()));
        self
    }

    pub fn with_suffix(mut self, row: [&str; 6]) -> Self {
        self.suffixes.push(row.map(String::from));
        self
    }
}

impl GenreTermsStore for FakeGenreTermsStore {
    async fn terms(
        &self,
        genre: &str,
        fallback: &str,
        lang: &str,
    ) -> Result<Vec<(String, String)>, AppError> {
        let of = |g: &str| {
            let mut rows: Vec<(String, String)> = self
                .terms
                .iter()
                .filter(|(rg, _, rl, _)| rg == g && rl == lang)
                .map(|(_, t, _, v)| (t.clone(), v.clone()))
                .collect();
            rows.sort();
            rows
        };
        Ok(of(genre).into_iter().chain(of(fallback)).collect())
    }

    async fn org_suffixes(&self) -> Result<Vec<[String; 6]>, AppError> {
        Ok(self.suffixes.clone())
    }

    async fn vectors(&self) -> Result<HashMap<String, Vec<f32>>, AppError> {
        Ok(
            GenreData::vectors(self.terms.iter().map(|(_, t, _, _)| t.as_str()))
                .into_iter()
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_genre_comes_before_the_fallback() {
        let s = FakeGenreTermsStore::default()
            .with_term("g", "b", "vi", "1")
            .with_term("global", "a", "vi", "2");
        let rows = s.terms("g", "global", "vi").await.unwrap();
        assert_eq!(rows[0].0, "b");
        assert_eq!(s.vectors().await.unwrap().len(), 2);
    }
}
