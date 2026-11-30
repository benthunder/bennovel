use crate::modules::cast::{CastAddress, CastPair, CastPerson, CastRepo};
use crate::shared::AppError;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

/// A kept row and the chapter that wrote it last.
type Kept<T> = (T, Option<i64>);
/// Address rows by (lang, from, to); lang "" is the raw one.
type AddressKey = (String, String, String);

/// In-memory `CastRepo` with the same rules: a row is written only from its chapter on,
/// and an empty word keeps the one saved.
#[derive(Default)]
pub struct FakeCastRepo {
    chapters: HashMap<i64, i64>,
    people: Mutex<BTreeMap<String, Kept<CastPerson>>>,
    address: Mutex<BTreeMap<AddressKey, Kept<CastAddress>>>,
}

impl FakeCastRepo {
    /// Chapters as (id, number).
    pub fn with_chapters(mut self, chapters: &[(i64, i64)]) -> Self {
        self.chapters.extend(chapters.iter().copied());
        self
    }
}

/// `new` unless it is empty.
fn or_kept(new: &str, kept: &str) -> String {
    match new.is_empty() {
        true => kept.into(),
        false => new.into(),
    }
}

/// Whether a row from `chapter` may replace one from `kept`.
fn not_before(chapter: Option<i64>, kept: Option<i64>) -> bool {
    chapter.unwrap_or(0) >= kept.unwrap_or(0)
}

impl CastRepo for FakeCastRepo {
    async fn chapter_number(&self, chapter_id: i64) -> Result<Option<i64>, AppError> {
        Ok(self.chapters.get(&chapter_id).copied())
    }

    async fn keep_person(
        &self,
        _novel_id: i64,
        p: &CastPerson,
        chapter: Option<i64>,
        _now: i64,
    ) -> Result<usize, AppError> {
        let mut people = self.people.lock().unwrap();
        let row = match people.get(&p.name) {
            Some((_, at)) if !not_before(chapter, *at) => return Ok(0),
            Some((old, _)) => CastPerson {
                name: p.name.clone(),
                gender: or_kept(&p.gender, &old.gender),
                age: or_kept(&p.age, &old.age),
            },
            None => p.clone(),
        };
        people.insert(p.name.clone(), (row, chapter));
        Ok(1)
    }

    async fn keep_address(
        &self,
        _novel_id: i64,
        lang: Option<&str>,
        a: &CastAddress,
        chapter: Option<i64>,
        _now: i64,
    ) -> Result<usize, AppError> {
        let key = (lang.unwrap_or("").to_string(), a.from.clone(), a.to.clone());
        let mut rows = self.address.lock().unwrap();
        let row = match rows.get(&key) {
            Some((_, at)) if !not_before(chapter, *at) => return Ok(0),
            Some((old, _)) => CastAddress {
                self_term: or_kept(&a.self_term, &old.self_term),
                other_term: or_kept(&a.other_term, &old.other_term),
                tone: or_kept(&a.tone, &old.tone),
                ..a.clone()
            },
            None => a.clone(),
        };
        rows.insert(key, (row, chapter));
        Ok(1)
    }

    async fn people(&self, _novel_id: i64) -> Result<Vec<CastPerson>, AppError> {
        let people = self.people.lock().unwrap();
        Ok(people
            .values()
            .map(|(p, _)| p.clone())
            .filter(|p| !p.gender.is_empty() || !p.age.is_empty())
            .collect())
    }

    async fn pairs(&self, _novel_id: i64, lang: &str) -> Result<Vec<CastPair>, AppError> {
        let rows = self.address.lock().unwrap();
        let done = |a: &CastAddress| rows.get(&(lang.to_string(), a.from.clone(), a.to.clone()));
        Ok(rows
            .iter()
            .filter(|(k, _)| k.0.is_empty())
            .map(|(_, (a, _))| CastPair {
                from: a.from.clone(),
                to: a.to.clone(),
                self_raw: a.self_term.clone(),
                calls_raw: a.other_term.clone(),
                tone: a.tone.clone(),
                self_term: done(a).map(|d| d.0.self_term.clone()),
                calls: done(a).map(|d| d.0.other_term.clone()),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_earlier_chapter_does_not_undo_a_later_one() {
        let repo = FakeCastRepo::default();
        let p = |gender: &str| CastPerson {
            name: "A".into(),
            gender: gender.into(),
            age: String::new(),
        };
        assert_eq!(
            repo.keep_person(1, &p("male"), Some(2), 0).await.unwrap(),
            1
        );
        assert_eq!(
            repo.keep_person(1, &p("female"), Some(1), 0).await.unwrap(),
            0
        );
        assert_eq!(repo.keep_person(1, &p(""), Some(3), 0).await.unwrap(), 1);
        assert_eq!(repo.people(1).await.unwrap()[0].gender, "male");
    }
}
