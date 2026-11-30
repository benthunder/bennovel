use super::name_rules::is_blocked;
use super::relation_kind::{rel_kind_in, rel_type};
use super::{BookWiki, NameIndex, NewRelation, WikiEntry, WikiRepo, WIKI_LANG};
use crate::shared::{now_ms, AppError};
use std::collections::{BTreeMap, HashSet};

/// Use cases of a book's wiki that need no AI.
pub struct WikiService<R: WikiRepo, N: NameIndex> {
    repo: R,
    names: N,
}

impl<R: WikiRepo, N: NameIndex> WikiService<R, N> {
    pub fn new(repo: R, names: N) -> Self {
        Self { repo, names }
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

    /// Unlinks `word` from an entry (a wrong alias, or a word the reader marked as it):
    /// the alias goes and the word is kept in `blocked`, so nothing adds it back.
    pub async fn unlink(&self, uid: &str, word: &str) -> Result<WikiEntry, AppError> {
        let word = word.trim();
        if word.is_empty() {
            return Err(invalid("wiki-word-empty"));
        }
        let (novel_id, e) = self.existing(uid).await?;
        let key = word.to_lowercase();
        let aliases: Vec<String> = e
            .aliases
            .iter()
            .filter(|a| a.trim().to_lowercase() != key)
            .cloned()
            .collect();
        let mut blocked = e.blocked;
        if !is_blocked(&blocked, word) {
            blocked.push(word.to_string());
        }
        self.repo
            .set_aliases(uid, &aliases, &blocked, now_ms())
            .await?;
        // why: the unlink is saved; a names table left stale is rebuilt on the next one.
        let _ = self.names.reindex(novel_id, WIKI_LANG).await;
        Ok(self.existing(uid).await?.1)
    }

    /// Lets words unlinked before be aliases again: the user wrote them back.
    pub async fn unblock(&self, uid: &str, words: &[String]) -> Result<(), AppError> {
        let Some((_, e)) = self.repo.entry(uid).await? else {
            return Ok(());
        };
        let blocked: Vec<String> = e
            .blocked
            .iter()
            .filter(|b| !is_blocked(words, b))
            .cloned()
            .collect();
        if blocked.len() == e.blocked.len() {
            return Ok(());
        }
        self.repo.set_blocked(uid, &blocked).await
    }

    /// A relation the user added; one removed before comes back. Returns its uid.
    pub async fn add_relation(
        &self,
        novel_id: i64,
        from_uid: &str,
        to_uid: &str,
        kind: &str,
        lang: &str,
        note: &str,
    ) -> Result<String, AppError> {
        if kind.trim().is_empty() || from_uid == to_uid {
            return Err(invalid("wiki-relation-invalid"));
        }
        self.existing(from_uid).await?;
        self.existing(to_uid).await?;
        let typed = rel_type(kind).is_some();
        let words = rel_kind_in(kind, lang);
        // A free relation is found by its words in any language.
        let kind = match typed {
            true => words,
            false => self
                .repo
                .relation_kind_named(from_uid, to_uid, &words)
                .await?
                .unwrap_or(words),
        };
        let note = note.trim();
        let now = now_ms();
        if let Some((uid, _)) = self.repo.relation(from_uid, to_uid, &kind).await? {
            self.repo.revive_relation(&uid, note, now).await?;
            return Ok(uid);
        }
        let labels = match typed {
            true => BTreeMap::new(),
            false => BTreeMap::from([(lang.to_string(), kind.clone())]),
        };
        let relation = NewRelation {
            novel_id,
            from_uid: from_uid.into(),
            to_uid: to_uid.into(),
            kind,
            labels,
            note: note.into(),
            first_chapter: None,
        };
        self.repo.insert_relation(&relation, now).await
    }

    async fn existing(&self, uid: &str) -> Result<(i64, WikiEntry), AppError> {
        self.repo
            .entry(uid)
            .await?
            .ok_or_else(|| invalid("wiki-entry-missing"))
    }
}

fn invalid(code: &str) -> AppError {
    AppError::Invalid(code.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeNameIndex, FakeWikiRepo};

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

    fn service() -> WikiService<FakeWikiRepo, FakeNameIndex> {
        WikiService::new(repo(), FakeNameIndex::default())
    }

    fn uids<T>(items: &[T], uid: impl Fn(&T) -> &str) -> Vec<String> {
        items.iter().map(|x| uid(x).to_string()).collect()
    }

    #[tokio::test]
    async fn load_returns_everything_with_auto_on_by_default() {
        let w = service().load(1).await.unwrap();
        assert_eq!(w.entries.len(), 3);
        assert_eq!(w.relations.len(), 2);
        assert!(w.auto);
        assert_eq!(w.last_error, None);
    }

    #[tokio::test]
    async fn at_chapter_hides_what_comes_later() {
        let w = service().at_chapter(1, 3).await.unwrap();
        assert_eq!(uids(&w.entries, |e| &e.uid), vec!["a", "c"]);
        assert_eq!(uids(&w.relations, |r| &r.uid), vec!["ac"]);
        let a = &w.entries[0];
        assert_eq!(a.summaries.get("vi").map(String::as_str), Some("young"));
    }

    #[tokio::test]
    async fn at_chapter_uses_the_latest_note_by_then() {
        let w = service().at_chapter(1, 9).await.unwrap();
        assert_eq!(
            w.entries[0].summaries.get("vi").map(String::as_str),
            Some("older")
        );
        assert_eq!(w.relations.len(), 2);
    }

    #[tokio::test]
    async fn removing_an_entry_drops_its_relations() {
        let s = service();
        s.remove("a").await.unwrap();
        let w = s.load(1).await.unwrap();
        assert_eq!(uids(&w.entries, |e| &e.uid), vec!["b", "c"]);
        assert!(w.relations.is_empty());
    }

    #[tokio::test]
    async fn remove_many_counts_only_live_entries() {
        let s = service();
        s.remove("a").await.unwrap();
        let n = s
            .remove_many(&["a".into(), "b".into(), "zz".into()])
            .await
            .unwrap();
        assert_eq!(n, 1);
    }

    #[tokio::test]
    async fn remove_relation_keeps_the_entries() {
        let s = service();
        s.remove_relation("ab").await.unwrap();
        let w = s.load(1).await.unwrap();
        assert_eq!(w.entries.len(), 3);
        assert_eq!(uids(&w.relations, |r| &r.uid), vec!["ac"]);
    }

    #[tokio::test]
    async fn unlink_drops_the_alias_blocks_the_word_and_reindexes() {
        let s = service();
        let e = s.unlink("a", " lin er ").await.unwrap();
        assert!(e.aliases.is_empty());
        assert_eq!(e.blocked, vec!["lin er"]);
        assert_eq!(s.names.calls(), vec![(1, "vi".to_string())]);
        // Unlinking it again doesn't block it twice.
        assert_eq!(s.unlink("a", "Lin Er").await.unwrap().blocked.len(), 1);
    }

    #[tokio::test]
    async fn unlink_refuses_a_blank_word_or_missing_entry() {
        let s = service();
        assert_eq!(
            s.unlink("a", " ").await.unwrap_err().to_string(),
            "wiki-word-empty"
        );
        assert_eq!(
            s.unlink("zz", "x").await.unwrap_err().to_string(),
            "wiki-entry-missing"
        );
    }

    #[tokio::test]
    async fn unblock_lets_a_word_back() {
        let s = service();
        s.unlink("a", "Lin Er").await.unwrap();
        s.unblock("a", &["LIN ER".into()]).await.unwrap();
        let (_, e) = s.existing("a").await.unwrap();
        assert!(e.blocked.is_empty());
    }

    #[tokio::test]
    async fn a_typed_relation_is_kept_by_its_code() {
        let s = service();
        let uid = s
            .add_relation(1, "b", "c", "sư phụ của", "vi", " note ")
            .await
            .unwrap();
        let r = s
            .repo
            .relations(1)
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.uid == uid)
            .unwrap();
        assert_eq!((r.kind.as_str(), r.note.as_str()), ("master_of", "note"));
        assert!(r.labels.is_empty());
    }

    #[tokio::test]
    async fn a_free_relation_keeps_its_words_and_is_found_again() {
        let s = service();
        let a = s
            .add_relation(1, "b", "c", "cứu mạng", "vi", "")
            .await
            .unwrap();
        let r = s
            .repo
            .relations(1)
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.uid == a)
            .unwrap();
        assert_eq!(r.labels.get("vi").map(String::as_str), Some("cứu mạng"));
        let again = s
            .add_relation(1, "b", "c", "cứu mạng", "vi", "later")
            .await
            .unwrap();
        assert_eq!(a, again);
    }

    #[tokio::test]
    async fn a_removed_relation_comes_back() {
        let s = service();
        s.remove_relation("ab").await.unwrap();
        let uid = s
            .add_relation(1, "a", "b", "friend_of", "vi", "")
            .await
            .unwrap();
        assert_eq!(uid, "ab");
    }

    #[tokio::test]
    async fn relations_need_two_existing_entries() {
        let s = service();
        let e = s
            .add_relation(1, "a", "a", "friend_of", "vi", "")
            .await
            .unwrap_err();
        assert_eq!(e.to_string(), "wiki-relation-invalid");
        let e = s
            .add_relation(1, "a", "zz", "friend_of", "vi", "")
            .await
            .unwrap_err();
        assert_eq!(e.to_string(), "wiki-entry-missing");
    }
}
