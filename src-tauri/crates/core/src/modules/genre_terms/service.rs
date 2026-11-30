use super::{prompts, GenreTerms, GenreTermsStore, OrgKind};
use crate::shared::AppError;
use std::collections::HashSet;

/// The genre whose terms every book gets.
pub const GLOBAL: &str = "global";
/// The genres whose prompts get the organisation kinds.
const SUFFIX_GENRES: &[&str] = &["wuxia", "xianxia"];

/// Use cases of the shared genre terms.
pub struct GenreTermsService<S: GenreTermsStore> {
    store: S,
}

impl<S: GenreTermsStore> GenreTermsService<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    /// The terms of `genre` and the global ones for a translation into `lang`; the
    /// genre's own term wins over the global one.
    pub async fn load(&self, genre: &str, lang: &str) -> Result<GenreTerms, AppError> {
        let mut seen = HashSet::new();
        let entries = self
            .store
            .terms(genre, GLOBAL, lang)
            .await?
            .into_iter()
            .filter(|(t, _)| seen.insert(t.to_lowercase()))
            .collect();
        let terms = GenreTerms::new(lang, entries);
        if !SUFFIX_GENRES.contains(&genre) {
            return Ok(terms.with_rules(prompts::names(lang), "", Vec::new()));
        }
        let kinds = self
            .store
            .org_suffixes()
            .await?
            .iter()
            .map(|r| OrgKind::from_row(r, lang))
            .collect();
        Ok(terms.with_rules(prompts::names(lang), prompts::suffix_head(lang), kinds))
    }

    /// Adds the phrases of `text` close to a term as spellings of it. Returns how many.
    pub async fn near(&self, terms: &mut GenreTerms, text: &str) -> Result<usize, AppError> {
        let phrases = terms.near_phrases(text);
        if phrases.is_empty() {
            return Ok(0);
        }
        let vectors = self.store.vectors().await?;
        Ok(terms.add_near(&phrases, &vectors))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeGenreTermsStore;

    fn store() -> FakeGenreTermsStore {
        FakeGenreTermsStore::default()
            .with_term("wuxia", "师兄", "vi", "sư huynh")
            .with_term("wuxia", "Võ Đang tông", "vi", "Võ Đang phái")
            .with_term(GLOBAL, "四川", "vi", "Tứ Xuyên")
            .with_term(GLOBAL, "师兄", "vi", "sư ca")
            .with_suffix(["phái", "Sect", "派", "파", "派", "m"])
    }

    #[tokio::test]
    async fn the_genre_s_term_wins_and_martial_genres_get_the_kinds() {
        let s = GenreTermsService::new(store());
        let t = s.load("wuxia", "vi").await.unwrap();
        assert_eq!(
            t.found("师兄 四川"),
            vec![("师兄", "sư huynh"), ("四川", "Tứ Xuyên")]
        );
        let p = t.prompt("武当派");
        assert!(p.contains("Hán Việt") && p.contains("→ phái: m"), "{p}");

        let romance = s.load("romance", "vi").await.unwrap();
        assert!(romance.found("师兄").contains(&("师兄", "sư ca")));
        assert!(!romance.prompt("武当派").contains("→ phái"));
    }

    #[tokio::test]
    async fn near_adds_other_spellings_through_the_vectors() {
        let s = GenreTermsService::new(store());
        let mut t = s.load("wuxia", "vi").await.unwrap();
        assert_eq!(s.near(&mut t, "Đệ tử Vo Dang Tong tới.").await.unwrap(), 1);
        assert_eq!(
            t.found("Vo Dang Tong"),
            vec![("Vo Dang Tong", "Võ Đang phái")]
        );
        assert_eq!(s.near(&mut t, "Không có ai.").await.unwrap(), 0);
    }
}
