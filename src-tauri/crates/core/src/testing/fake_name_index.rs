use crate::modules::wiki::{NameIndex, NearName, NearRelation};
use crate::shared::AppError;
use std::sync::Mutex;

/// Records each `reindex` call as (novel_id, lang), and each `move_entry` as (from, into);
/// answers the searches with what it was given.
#[derive(Default)]
pub struct FakeNameIndex {
    calls: Mutex<Vec<(i64, String)>>,
    moves: Mutex<Vec<(String, String)>>,
    /// (phrase, nearest name, distance).
    near: Vec<(String, NearName, f32)>,
    relations: Vec<(NearRelation, f32)>,
    pairs: Vec<(String, String, f32)>,
    /// What `reindex` returns.
    indexed: usize,
}

impl FakeNameIndex {
    pub fn calls(&self) -> Vec<(i64, String)> {
        self.calls.lock().unwrap().clone()
    }

    pub fn moves(&self) -> Vec<(String, String)> {
        self.moves.lock().unwrap().clone()
    }

    /// `phrase` lands next to entry `uid`'s name `raw`, at `d`.
    pub fn with_near(mut self, phrase: &str, uid: &str, raw: &str, d: f32) -> Self {
        let name = NearName {
            raw: raw.into(),
            translated: String::new(),
            kind: "character".into(),
            entry_uid: uid.into(),
        };
        self.near.push((phrase.into(), name, d));
        self
    }

    /// A relation from `from` to `to`, at `d` from any query.
    pub fn with_relation(mut self, from: &str, kind: &str, to: &str, d: f32) -> Self {
        let r = NearRelation {
            from: from.into(),
            kind: kind.into(),
            to: to.into(),
            note: String::new(),
        };
        self.relations.push((r, d));
        self
    }

    /// Entries `a` and `b` have names `d` apart.
    pub fn with_pair(mut self, a: &str, b: &str, d: f32) -> Self {
        self.pairs.push((a.into(), b.into(), d));
        self
    }

    /// `reindex` gives `n` names a vector.
    pub fn indexing(mut self, n: usize) -> Self {
        self.indexed = n;
        self
    }
}

impl NameIndex for FakeNameIndex {
    async fn reindex(&self, novel_id: i64, lang: &str) -> Result<usize, AppError> {
        self.calls.lock().unwrap().push((novel_id, lang.into()));
        Ok(self.indexed)
    }

    async fn move_entry(&self, from: &str, into: &str) -> Result<(), AppError> {
        self.moves.lock().unwrap().push((from.into(), into.into()));
        Ok(())
    }

    async fn nearest(
        &self,
        _novel_id: i64,
        _lang: &str,
        phrases: &[String],
    ) -> Result<Vec<Option<(NearName, f32)>>, AppError> {
        Ok(phrases
            .iter()
            .map(|p| {
                self.near
                    .iter()
                    .find(|(q, _, _)| q == p)
                    .map(|(_, n, d)| (n.clone(), *d))
            })
            .collect())
    }

    async fn near_relations(
        &self,
        _novel_id: i64,
        _query: &str,
        limit: usize,
    ) -> Result<Vec<(NearRelation, f32)>, AppError> {
        Ok(self.relations.iter().take(limit).cloned().collect())
    }

    async fn close_pairs(
        &self,
        _novel_id: i64,
        _lang: &str,
        max: f32,
    ) -> Result<Vec<(String, String, f32)>, AppError> {
        Ok(self.pairs.iter().filter(|p| p.2 < max).cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn records_calls_and_answers_what_it_was_given() {
        let names = FakeNameIndex::default()
            .with_near("Lin", "a", "林", 0.1)
            .with_pair("a", "b", 0.01);
        names.reindex(3, "vi").await.unwrap();
        assert_eq!(names.calls(), vec![(3, "vi".to_string())]);
        let near = names
            .nearest(3, "vi", &["Lin".into(), "x".into()])
            .await
            .unwrap();
        assert_eq!(near[0].as_ref().unwrap().0.entry_uid, "a");
        assert!(near[1].is_none());
        assert_eq!(names.close_pairs(3, "vi", 0.05).await.unwrap().len(), 1);
    }
}
