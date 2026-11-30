use super::name_rules::{is_blocked, kept_aliases};
use super::relation_kind::{rel_kind_in, rel_type};
use super::{
    skip_key, BookWiki, EntryFields, NameIndex, NewRelation, TranslationRewriter, WikiEntry,
    WikiEntryInput, WikiRepo, RAW, WIKI_LANG,
};
use crate::modules::replace_rules::Rule;
use crate::shared::{now_ms, AppError};
use std::collections::{BTreeMap, HashSet};

/// Use cases of a book's wiki that need no AI.
pub struct WikiService<R: WikiRepo, N: NameIndex, T: TranslationRewriter> {
    repo: R,
    names: N,
    rewriter: T,
}

impl<R: WikiRepo, N: NameIndex, T: TranslationRewriter> WikiService<R, N, T> {
    pub fn new(repo: R, names: N, rewriter: T) -> Self {
        Self {
            repo,
            names,
            rewriter,
        }
    }

    /// Saves an entry the user wrote or edited; it is theirs from now on. A name used
    /// before (even by a removed entry) brings that entry back. When the shown name
    /// changed, the translations are written over with the new one.
    pub async fn save(&self, novel_id: i64, input: WikiEntryInput) -> Result<WikiEntry, AppError> {
        let uid = input.uid.clone().filter(|u| !u.is_empty());
        // Only an edit of a live entry renames it in the translations.
        let before = match &uid {
            Some(uid) => self
                .repo
                .entries(novel_id)
                .await?
                .into_iter()
                .find(|e| &e.uid == uid),
            None => None,
        };
        let mut fields = EntryFields::from_user(input)?;
        let own = match &uid {
            Some(uid) => match self.repo.entry(uid).await? {
                Some((book, e)) if book == novel_id => Some((uid.clone(), e)),
                _ => return Err(invalid("wiki-entry-missing")),
            },
            None => match self.repo.entry_named(novel_id, &fields.name).await? {
                Some(uid) => Some(self.existing(&uid).await.map(|(_, e)| (uid, e))?),
                None => None,
            },
        };
        let taken = self.repo.entry_named(novel_id, &fields.name).await?;
        if taken.is_some() && taken.as_deref() != own.as_ref().map(|(u, _)| u.as_str()) {
            return Err(invalid("wiki-name-taken"));
        }
        let now = now_ms();
        let saved_uid = match &own {
            Some((uid, e)) => {
                fields.aliases =
                    kept_aliases(&fields.aliases, &fields.name, &fields.names, &e.blocked);
                self.repo.update_entry(uid, &fields, now).await?;
                uid.clone()
            }
            None => {
                fields.aliases = kept_aliases(&fields.aliases, &fields.name, &fields.names, &[]);
                self.repo.insert_entry(novel_id, &fields, now).await?
            }
        };
        let (_, saved) = self.existing(&saved_uid).await?;
        if let Some(rule) = before.and_then(|b| rename(&b, &saved)) {
            self.rewriter.rewrite(novel_id, &[rule]).await?;
        }
        self.names.reindex(novel_id, WIKI_LANG).await?;
        Ok(saved)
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

    /// Entries matching `query`: the exact name first, then names containing it.
    pub async fn search(&self, novel_id: i64, query: &str) -> Result<Vec<WikiEntry>, AppError> {
        let q = query.trim().to_lowercase();
        let all = self.repo.entries(novel_id).await?;
        if q.is_empty() {
            return Ok(all.into_iter().take(SEARCH_MAX).collect());
        }
        let mut found: Vec<WikiEntry> = all.into_iter().filter(|e| mentions(e, &q)).collect();
        found.sort_by_key(|e| {
            let name = e.name.to_lowercase();
            (name != q, !name.contains(&q), e.name.clone())
        });
        found.truncate(SEARCH_MAX);
        Ok(found)
    }

    /// How many entries lack a name or description in `lang`, and free relations words
    /// in it. `RAW` (or the book's own language) asks only for descriptions.
    pub async fn missing(&self, novel_id: i64, lang: &str) -> Result<usize, AppError> {
        let raw = lang == RAW || lang == self.repo.book_lang(novel_id).await?;
        let entries = self.repo.entries(novel_id).await?;
        let mut n = entries
            .iter()
            .filter(|e| {
                let no_name = !raw && !e.names.contains_key(lang);
                let no_summary = !e.summaries.is_empty() && !e.summaries.contains_key(lang);
                no_name || no_summary
            })
            .count();
        if !raw {
            n += self
                .repo
                .relations(novel_id)
                .await?
                .iter()
                .filter(|r| rel_type(&r.kind).is_none() && !r.labels.contains_key(lang))
                .count();
        }
        Ok(n)
    }

    /// Makes `uids` (lowest first) the ladder `system`: each live level takes its place
    /// as its rank (from 1) and the ladder's name. Returns the levels set.
    pub async fn set_ladder(
        &self,
        novel_id: i64,
        system: &str,
        uids: &[String],
    ) -> Result<usize, AppError> {
        let system = system.trim();
        let levels = self.repo.entries(novel_id).await?;
        let now = now_ms();
        let mut done = 0;
        for (i, uid) in uids.iter().enumerate() {
            let Some(e) = levels.iter().find(|e| &e.uid == uid && e.kind == "level") else {
                continue;
            };
            let mut meta = e.meta.clone();
            meta.system = system.to_string();
            self.repo.set_level(uid, i as i64 + 1, &meta, now).await?;
            done += 1;
        }
        Ok(done)
    }

    /// Sets a merge suggestion aside: the same entries are never suggested together again.
    pub async fn skip_merge(&self, novel_id: i64, uids: &[String]) -> Result<(), AppError> {
        let key = skip_key(uids.iter().map(String::as_str));
        self.repo.add_skip(novel_id, &key, now_ms()).await
    }

    async fn existing(&self, uid: &str) -> Result<(i64, WikiEntry), AppError> {
        self.repo
            .entry(uid)
            .await?
            .ok_or_else(|| invalid("wiki-entry-missing"))
    }
}

/// The rule writing `before`'s shown name over with `after`'s, when it changed and the
/// old one is long enough to find safely and not part of the new one.
fn rename(before: &WikiEntry, after: &WikiEntry) -> Option<Rule> {
    let (from, to) = (before.shown(), after.shown());
    let ok = !to.is_empty() && from != to && from.chars().count() >= 2 && !to.contains(from);
    ok.then(|| Rule {
        find: from.into(),
        replace: to.into(),
    })
}

/// Entries a search shows at most.
const SEARCH_MAX: usize = 50;

/// Whether `e` mentions `q` (lower case) in its names, aliases or descriptions.
fn mentions(e: &WikiEntry, q: &str) -> bool {
    let has = |s: &str| s.to_lowercase().contains(q);
    has(&e.name)
        || e.aliases.iter().any(|a| has(a))
        || e.names.values().any(|n| has(n))
        || e.summaries.values().any(|s| has(s))
}

fn invalid(code: &str) -> AppError {
    AppError::Invalid(code.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeNameIndex, FakeTranslationRewriter, FakeWikiRepo};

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

    type Service = WikiService<FakeWikiRepo, FakeNameIndex, FakeTranslationRewriter>;

    fn service() -> Service {
        WikiService::new(
            repo(),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        )
    }

    fn input(uid: Option<&str>, name: &str, vi: &str) -> WikiEntryInput {
        serde_json::from_value(serde_json::json!({
            "uid": uid,
            "kind": "character",
            "name": name,
            "names": {"vi": vi},
            "aliases": ["Lin Er", "Lão Lin"],
        }))
        .unwrap()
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

    #[tokio::test]
    async fn save_adds_a_new_entry_and_reindexes() {
        let s = service();
        let e = s.save(1, input(None, "Mo Fan", "Mạc Phàm")).await.unwrap();
        assert_eq!((e.name.as_str(), e.source.as_str()), ("Mo Fan", "user"));
        assert_eq!(s.names.calls(), vec![(1, "vi".to_string())]);
        assert!(s.rewriter.calls().is_empty());
    }

    #[tokio::test]
    async fn renaming_writes_the_new_name_over_the_translations() {
        let s = service();
        s.save(1, input(Some("a"), "a", "Lâm Động")).await.unwrap();
        s.save(1, input(Some("a"), "a", "Lâm Đông")).await.unwrap();
        let calls = s.rewriter.calls();
        let last = &calls.last().unwrap().1[0];
        assert_eq!(
            (last.find.as_str(), last.replace.as_str()),
            ("Lâm Động", "Lâm Đông")
        );
    }

    #[tokio::test]
    async fn saving_keeps_unlinked_words_out_of_the_aliases() {
        let s = service();
        s.unlink("a", "Lão Lin").await.unwrap();
        let e = s.save(1, input(Some("a"), "a", "Lâm")).await.unwrap();
        assert_eq!(e.aliases, vec!["Lin Er"]);
    }

    #[tokio::test]
    async fn a_name_another_entry_has_is_taken() {
        let s = service();
        let e = s.save(1, input(Some("a"), "b", "x")).await.unwrap_err();
        assert_eq!(e.to_string(), "wiki-name-taken");
        let e = s.save(1, input(Some("zz"), "q", "x")).await.unwrap_err();
        assert_eq!(e.to_string(), "wiki-entry-missing");
    }

    #[tokio::test]
    async fn saving_a_removed_name_brings_the_entry_back() {
        let s = service();
        s.remove("c").await.unwrap();
        let e = s.save(1, input(None, "c", "Ba")).await.unwrap();
        assert_eq!(e.uid, "c");
        assert_eq!(s.load(1).await.unwrap().entries.len(), 3);
    }

    #[tokio::test]
    async fn search_puts_the_exact_name_first() {
        let s = service();
        s.save(1, input(None, "Lin Dong", "Lâm Động"))
            .await
            .unwrap();
        let found = s.search(1, " LIN ").await.unwrap();
        let names: Vec<&str> = found.iter().map(|e| e.name.as_str()).collect();
        // "a", "b", "c" match by their alias "Lin Er".
        assert_eq!(names, vec!["Lin Dong", "a", "b", "c"]);
        assert_eq!(s.search(1, "lâm động").await.unwrap().len(), 1);
        assert_eq!(s.search(1, "").await.unwrap().len(), 4);
    }

    #[tokio::test]
    async fn missing_counts_names_descriptions_and_free_relations() {
        let s = service();
        // 3 entries without an English name or description, 0 free relations.
        assert_eq!(s.missing(1, "en").await.unwrap(), 3);
        s.add_relation(1, "b", "c", "cứu mạng", "vi", "")
            .await
            .unwrap();
        assert_eq!(s.missing(1, "en").await.unwrap(), 4);
        // The book's own language only asks for descriptions, which are there.
        assert_eq!(s.missing(1, "vi").await.unwrap(), 0);
        assert_eq!(s.missing(1, "raw").await.unwrap(), 3);
    }

    #[tokio::test]
    async fn set_ladder_ranks_only_live_levels() {
        let s = service();
        let lv = |name: &str| {
            serde_json::from_value(serde_json::json!({"kind": "level", "name": name})).unwrap()
        };
        let low = s.save(1, lv("Luyện Khí")).await.unwrap();
        let high = s.save(1, lv("Trúc Cơ")).await.unwrap();
        let n = s
            .set_ladder(
                1,
                " Tu tiên ",
                &[low.uid.clone(), "a".into(), high.uid.clone()],
            )
            .await
            .unwrap();
        assert_eq!(n, 2);
        let all = s.load(1).await.unwrap().entries;
        let high = all.iter().find(|e| e.uid == high.uid).unwrap();
        assert_eq!((high.rank, high.meta.system.as_str()), (Some(3), "Tu tiên"));
    }

    #[tokio::test]
    async fn skip_merge_records_the_sorted_key() {
        let s = service();
        s.skip_merge(1, &["b".into(), "a".into()]).await.unwrap();
        assert_eq!(s.repo.skips(), vec!["a+b"]);
    }
}
