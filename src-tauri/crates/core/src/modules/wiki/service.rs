use super::{BookWiki, WikiRepo};
use crate::shared::{now_ms, AppError};
use std::collections::HashSet;

/// Use cases of a book's wiki that need no AI.
pub struct WikiService<R: WikiRepo> {
    repo: R,
}

impl<R: WikiRepo> WikiService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    pub async fn load(&self, novel_id: i64) -> Result<BookWiki, AppError> {
        let (auto, last_error) = self.repo.state(novel_id).await?;
        Ok(BookWiki {
            entries: self.repo.entries(novel_id).await?,
            relations: self.repo.relations(novel_id).await?,
            auto,
            last_error,
        })
    }

    /// What the wiki knew by chapter `number` (from 1), so the reader sees no spoilers:
    /// entries and relations met by then, and an entry with notes described as it was.
    pub async fn at_chapter(&self, novel_id: i64, number: i64) -> Result<BookWiki, AppError> {
        let known = |first: Option<i64>| first.is_none_or(|c| c <= number);
        let notes = self.repo.notes(novel_id).await?;
        let mut wiki = self.load(novel_id).await?;
        wiki.entries.retain(|e| known(e.first_chapter));
        for e in &mut wiki.entries {
            let mine: Vec<_> = notes.iter().filter(|n| n.entry_uid == e.uid).collect();
            if !mine.is_empty() {
                e.summaries = mine
                    .into_iter()
                    .filter(|n| n.chapter <= number)
                    .map(|n| (n.lang.clone(), n.summary.clone()))
                    .collect();
            }
        }
        let uids: HashSet<&str> = wiki.entries.iter().map(|e| e.uid.as_str()).collect();
        wiki.relations.retain(|r| {
            known(r.first_chapter)
                && uids.contains(r.from_uid.as_str())
                && uids.contains(r.to_uid.as_str())
        });
        Ok(wiki)
    }

    pub async fn remove(&self, uid: &str) -> Result<(), AppError> {
        self.remove_many(&[uid.to_string()]).await.map(|_| ())
    }

    /// The user's selection, all or none; returns how many were removed.
    pub async fn remove_many(&self, uids: &[String]) -> Result<usize, AppError> {
        self.repo.remove_entries(uids, now_ms()).await
    }

    pub async fn remove_relation(&self, uid: &str) -> Result<(), AppError> {
        self.repo.remove_relation(uid, now_ms()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn repo() -> FakeWikiRepo {
        FakeWikiRepo::default()
            .with_entry("a", Some(1))
            .with_entry("b", Some(5))
            .with_entry("c", None)
            .with_relation("ab", "a", "b", Some(1))
            .with_relation("ac", "a", "c", Some(3))
            .with_note("a", "vi", 1, "young")
            .with_note("a", "vi", 4, "older")
    }

    fn uids<T>(items: &[T], uid: impl Fn(&T) -> &str) -> Vec<String> {
        items.iter().map(|x| uid(x).to_string()).collect()
    }

    #[tokio::test]
    async fn load_returns_everything_with_auto_on_by_default() {
        let w = WikiService::new(repo()).load(1).await.unwrap();
        assert_eq!(w.entries.len(), 3);
        assert_eq!(w.relations.len(), 2);
        assert!(w.auto);
        assert_eq!(w.last_error, None);
    }

    #[tokio::test]
    async fn at_chapter_hides_what_comes_later() {
        let w = WikiService::new(repo()).at_chapter(1, 3).await.unwrap();
        assert_eq!(uids(&w.entries, |e| &e.uid), vec!["a", "c"]);
        assert_eq!(uids(&w.relations, |r| &r.uid), vec!["ac"]);
        let a = &w.entries[0];
        assert_eq!(a.summaries.get("vi").map(String::as_str), Some("young"));
    }

    #[tokio::test]
    async fn at_chapter_uses_the_latest_note_by_then() {
        let w = WikiService::new(repo()).at_chapter(1, 9).await.unwrap();
        assert_eq!(
            w.entries[0].summaries.get("vi").map(String::as_str),
            Some("older")
        );
        assert_eq!(w.relations.len(), 2);
    }

    #[tokio::test]
    async fn removing_an_entry_drops_its_relations() {
        let s = WikiService::new(repo());
        s.remove("a").await.unwrap();
        let w = s.load(1).await.unwrap();
        assert_eq!(uids(&w.entries, |e| &e.uid), vec!["b", "c"]);
        assert!(w.relations.is_empty());
    }

    #[tokio::test]
    async fn remove_many_counts_only_live_entries() {
        let s = WikiService::new(repo());
        s.remove("a").await.unwrap();
        let n = s
            .remove_many(&["a".into(), "b".into(), "zz".into()])
            .await
            .unwrap();
        assert_eq!(n, 1);
    }

    #[tokio::test]
    async fn remove_relation_keeps_the_entries() {
        let s = WikiService::new(repo());
        s.remove_relation("ab").await.unwrap();
        let w = s.load(1).await.unwrap();
        assert_eq!(w.entries.len(), 3);
        assert_eq!(uids(&w.relations, |r| &r.uid), vec!["ac"]);
    }
}
