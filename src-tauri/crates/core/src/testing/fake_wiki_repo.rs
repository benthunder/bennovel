use crate::modules::wiki::{
    EntryFields, NewRelation, WikiBookSettings, WikiEntry, WikiEntryStore, WikiMergeStore,
    WikiMeta, WikiNote, WikiReader, WikiRelation, WikiRelationStore, WikiUpgradeRepo,
};
use crate::shared::AppError;
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

/// In-memory `WikiRepo` for book 1; removed rows stay, flagged, as in the real store.
#[derive(Default)]
pub struct FakeWikiRepo {
    /// (entry, removed).
    entries: Mutex<Vec<(WikiEntry, bool)>>,
    /// (relation, removed).
    relations: Mutex<Vec<(WikiRelation, bool)>>,
    notes: Mutex<Vec<WikiNote>>,
    skips: Mutex<Vec<String>>,
    titles: Vec<String>,
    error: Mutex<Option<String>>,
    lang: Option<String>,
    /// Unset means on.
    off: Mutex<bool>,
}

impl FakeWikiRepo {
    /// A character `uid` (also its name) with alias "Lin Er".
    pub fn with_entry(self, uid: &str, first_chapter: Option<i64>) -> Self {
        let entry = WikiEntry {
            uid: uid.into(),
            kind: "character".into(),
            name: uid.into(),
            names: BTreeMap::new(),
            aliases: vec!["Lin Er".into()],
            blocked: vec![],
            summaries: BTreeMap::from([("vi".to_string(), format!("about {uid}"))]),
            rank: None,
            meta: WikiMeta::default(),
            first_chapter,
            first_chapter_shown: None,
            source: "ai".into(),
            updated_at: 0,
        };
        self.entries.lock().unwrap().push((entry, false));
        self
    }

    /// Any entry, as given.
    pub fn with(self, entry: WikiEntry) -> Self {
        self.entries.lock().unwrap().push((entry, false));
        self
    }

    /// `name` is a chapter's title in book 1.
    pub fn with_title(mut self, name: &str) -> Self {
        self.titles.push(name.into());
        self
    }

    /// Book 1 is written in `lang` (Vietnamese otherwise).
    pub fn in_lang(mut self, lang: &str) -> Self {
        self.lang = Some(lang.into());
        self
    }

    /// The last error kept by `set_error`.
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }

    pub fn with_relation(self, uid: &str, from: &str, to: &str, first: Option<i64>) -> Self {
        let relation = WikiRelation {
            uid: uid.into(),
            from_uid: from.into(),
            to_uid: to.into(),
            kind: "friend_of".into(),
            labels: BTreeMap::new(),
            note: String::new(),
            first_chapter: first,
            first_chapter_shown: None,
        };
        self.relations.lock().unwrap().push((relation, false));
        self
    }

    pub fn with_note(self, entry_uid: &str, lang: &str, chapter: i64, summary: &str) -> Self {
        self.notes.lock().unwrap().push(WikiNote {
            entry_uid: entry_uid.into(),
            lang: lang.into(),
            chapter,
            summary: summary.into(),
        });
        self
    }

    /// Keys recorded by `add_skip`.
    pub fn skips(&self) -> Vec<String> {
        self.skips.lock().unwrap().clone()
    }

    fn live_uids(&self) -> Vec<String> {
        let entries = self.entries.lock().unwrap();
        entries
            .iter()
            .filter(|(_, removed)| !removed)
            .map(|(e, _)| e.uid.clone())
            .collect()
    }

    fn edit_entry(&self, uid: &str, f: impl FnOnce(&mut WikiEntry)) {
        let mut entries = self.entries.lock().unwrap();
        if let Some((e, _)) = entries.iter_mut().find(|(e, _)| e.uid == uid) {
            f(e);
        }
    }
}

fn fill(e: &mut WikiEntry, f: &EntryFields, at: i64) {
    e.kind = f.kind.clone();
    e.name = f.name.clone();
    e.names = f.names.clone();
    e.aliases = f.aliases.clone();
    e.summaries = f.summaries.clone();
    e.rank = f.rank;
    e.meta = f.meta.clone();
    e.source = f.source.clone();
    e.updated_at = at;
}

impl WikiReader for FakeWikiRepo {
    async fn entries(&self, _novel_id: i64) -> Result<Vec<WikiEntry>, AppError> {
        let entries = self.entries.lock().unwrap();
        Ok(entries
            .iter()
            .filter(|(_, removed)| !removed)
            .map(|(e, _)| e.clone())
            .collect())
    }

    async fn relations(&self, _novel_id: i64) -> Result<Vec<WikiRelation>, AppError> {
        let live = self.live_uids();
        let relations = self.relations.lock().unwrap();
        Ok(relations
            .iter()
            .filter(|(r, removed)| {
                !removed && live.contains(&r.from_uid) && live.contains(&r.to_uid)
            })
            .map(|(r, _)| r.clone())
            .collect())
    }

    async fn state(&self, _novel_id: i64) -> Result<(bool, Option<String>), AppError> {
        Ok((!*self.off.lock().unwrap(), self.error()))
    }

    async fn notes(&self, _novel_id: i64) -> Result<Vec<WikiNote>, AppError> {
        Ok(self.notes.lock().unwrap().clone())
    }

    async fn entry(&self, uid: &str) -> Result<Option<(i64, WikiEntry)>, AppError> {
        let entries = self.entries.lock().unwrap();
        Ok(entries
            .iter()
            .find(|(e, _)| e.uid == uid)
            .map(|(e, _)| (1, e.clone())))
    }

    async fn relation_kind_named(
        &self,
        from: &str,
        to: &str,
        words: &str,
    ) -> Result<Option<String>, AppError> {
        let relations = self.relations.lock().unwrap();
        Ok(relations
            .iter()
            .map(|(r, _)| r)
            .find(|r| {
                r.from_uid == from
                    && r.to_uid == to
                    && (r.kind == words || r.labels.values().any(|l| l == words))
            })
            .map(|r| r.kind.clone()))
    }

    async fn relation(
        &self,
        from: &str,
        to: &str,
        kind: &str,
    ) -> Result<Option<(String, bool)>, AppError> {
        let relations = self.relations.lock().unwrap();
        Ok(relations
            .iter()
            .find(|(r, _)| r.from_uid == from && r.to_uid == to && r.kind == kind)
            .map(|(r, removed)| (r.uid.clone(), *removed)))
    }

    async fn entry_named(&self, _novel_id: i64, name: &str) -> Result<Option<String>, AppError> {
        let entries = self.entries.lock().unwrap();
        Ok(entries
            .iter()
            .find(|(e, _)| e.name == name)
            .map(|(e, _)| e.uid.clone()))
    }

    async fn name_holder(
        &self,
        _novel_id: i64,
        name: &str,
        uid: &str,
    ) -> Result<Option<(String, bool)>, AppError> {
        let entries = self.entries.lock().unwrap();
        Ok(entries
            .iter()
            .find(|(e, _)| e.name == name && e.uid != uid)
            .map(|(e, removed)| (e.uid.clone(), *removed)))
    }

    async fn book_lang(&self, _novel_id: i64) -> Result<String, AppError> {
        Ok(self.lang.clone().unwrap_or_else(|| "vi".into()))
    }

    async fn names_lang(&self, novel_id: i64) -> Result<String, AppError> {
        self.book_lang(novel_id).await
    }

    async fn entry_by_name(
        &self,
        _novel_id: i64,
        name: &str,
    ) -> Result<Option<(WikiEntry, bool)>, AppError> {
        let name = name.trim();
        let entries = self.entries.lock().unwrap();
        let mut found: Vec<&(WikiEntry, bool)> = entries
            .iter()
            .filter(|(e, _)| e.name == name || e.aliases.iter().any(|a| a == name))
            .collect();
        found.sort_by_key(|(e, removed)| (*removed, e.name != name));
        Ok(found.first().map(|(e, removed)| (e.clone(), *removed)))
    }

    async fn is_chapter_title(&self, _novel_id: i64, name: &str) -> Result<bool, AppError> {
        Ok(self.titles.iter().any(|t| t == name.trim()))
    }

    async fn skips(&self, _novel_id: i64) -> Result<HashSet<String>, AppError> {
        Ok(self.skips.lock().unwrap().iter().cloned().collect())
    }
}

impl WikiEntryStore for FakeWikiRepo {
    async fn remove_entries(&self, uids: &[String], _at: i64) -> Result<usize, AppError> {
        let mut n = 0;
        for (e, removed) in self.entries.lock().unwrap().iter_mut() {
            if !*removed && uids.contains(&e.uid) {
                *removed = true;
                n += 1;
            }
        }
        Ok(n)
    }

    async fn set_aliases(
        &self,
        uid: &str,
        aliases: &[String],
        blocked: &[String],
        at: i64,
    ) -> Result<(), AppError> {
        self.edit_entry(uid, |e| {
            e.aliases = aliases.to_vec();
            e.blocked = blocked.to_vec();
            e.updated_at = at;
        });
        Ok(())
    }

    async fn set_blocked(&self, uid: &str, blocked: &[String]) -> Result<(), AppError> {
        self.edit_entry(uid, |e| e.blocked = blocked.to_vec());
        Ok(())
    }

    async fn update_entry(&self, uid: &str, f: &EntryFields, at: i64) -> Result<(), AppError> {
        let mut entries = self.entries.lock().unwrap();
        if let Some((e, removed)) = entries.iter_mut().find(|(e, _)| e.uid == uid) {
            fill(e, f, at);
            *removed = false;
        }
        Ok(())
    }

    async fn insert_entry(
        &self,
        _novel_id: i64,
        f: &EntryFields,
        first_chapter: Option<i64>,
        at: i64,
    ) -> Result<String, AppError> {
        let mut entries = self.entries.lock().unwrap();
        let uid = format!("e{}", entries.len() + 1);
        let mut e = WikiEntry {
            uid: uid.clone(),
            kind: String::new(),
            name: String::new(),
            names: BTreeMap::new(),
            aliases: vec![],
            blocked: vec![],
            summaries: BTreeMap::new(),
            rank: None,
            meta: WikiMeta::default(),
            first_chapter,
            first_chapter_shown: None,
            source: String::new(),
            updated_at: 0,
        };
        fill(&mut e, f, at);
        entries.push((e, false));
        Ok(uid)
    }

    async fn free_name(&self, uid: &str, at: i64) -> Result<(), AppError> {
        let mut entries = self.entries.lock().unwrap();
        if let Some((e, true)) = entries.iter_mut().find(|(e, _)| e.uid == uid) {
            e.name = format!("{} #{}", e.name, e.uid);
            e.updated_at = at;
        }
        Ok(())
    }

    async fn set_level(
        &self,
        uid: &str,
        rank: i64,
        meta: &WikiMeta,
        at: i64,
    ) -> Result<(), AppError> {
        self.edit_entry(uid, |e| {
            e.rank = Some(rank);
            e.meta = meta.clone();
            e.source = "user".into();
            e.updated_at = at;
        });
        Ok(())
    }

    async fn put_note(&self, note: &WikiNote) -> Result<(), AppError> {
        let mut notes = self.notes.lock().unwrap();
        notes.retain(|n| {
            (n.entry_uid.as_str(), n.lang.as_str(), n.chapter)
                != (note.entry_uid.as_str(), note.lang.as_str(), note.chapter)
        });
        notes.push(note.clone());
        Ok(())
    }

    async fn set_first_chapter(&self, uid: &str, first: Option<i64>) -> Result<(), AppError> {
        self.edit_entry(uid, |e| e.first_chapter = first);
        Ok(())
    }

    async fn set_entry_words(
        &self,
        uid: &str,
        names: &BTreeMap<String, String>,
        summaries: &BTreeMap<String, String>,
        at: Option<i64>,
    ) -> Result<(), AppError> {
        self.edit_entry(uid, |e| {
            e.names = names.clone();
            e.summaries = summaries.clone();
            e.updated_at = at.unwrap_or(e.updated_at);
        });
        Ok(())
    }
}

impl WikiRelationStore for FakeWikiRepo {
    async fn remove_relation(&self, uid: &str, _at: i64) -> Result<(), AppError> {
        for (r, removed) in self.relations.lock().unwrap().iter_mut() {
            if r.uid == uid {
                *removed = true;
            }
        }
        Ok(())
    }

    async fn revive_relation(&self, uid: &str, note: &str, _at: i64) -> Result<(), AppError> {
        for (r, removed) in self.relations.lock().unwrap().iter_mut() {
            if r.uid == uid {
                *removed = false;
                if !note.is_empty() {
                    r.note = note.into();
                }
            }
        }
        Ok(())
    }

    async fn insert_relation(&self, n: &NewRelation, _at: i64) -> Result<String, AppError> {
        let mut relations = self.relations.lock().unwrap();
        let uid = format!("r{}", relations.len() + 1);
        let relation = WikiRelation {
            uid: uid.clone(),
            from_uid: n.from_uid.clone(),
            to_uid: n.to_uid.clone(),
            kind: n.kind.clone(),
            labels: n.labels.clone(),
            note: n.note.clone(),
            first_chapter: n.first_chapter,
            first_chapter_shown: None,
        };
        relations.push((relation, false));
        Ok(uid)
    }

    async fn set_relation_labels(
        &self,
        uid: &str,
        labels: &BTreeMap<String, String>,
        _at: Option<i64>,
    ) -> Result<(), AppError> {
        let mut rels = self.relations.lock().unwrap();
        if let Some((r, _)) = rels.iter_mut().find(|(r, _)| r.uid == uid) {
            r.labels = labels.clone();
        }
        Ok(())
    }
}

impl WikiMergeStore for FakeWikiRepo {
    async fn move_relations(&self, from: &str, into: &str, _at: i64) -> Result<(), AppError> {
        let mut relations = self.relations.lock().unwrap();
        let has = |rs: &[(WikiRelation, bool)], f: &str, t: &str, k: &str| {
            rs.iter()
                .any(|(r, _)| r.from_uid == f && r.to_uid == t && r.kind == k)
        };
        let snapshot = relations.clone();
        for (r, removed) in relations.iter_mut().filter(|(_, removed)| !removed) {
            let between = (r.from_uid == from && r.to_uid == into)
                || (r.from_uid == into && r.to_uid == from);
            let taken = (r.from_uid == from && has(&snapshot, into, &r.to_uid, &r.kind))
                || (r.to_uid == from && has(&snapshot, &r.from_uid, into, &r.kind));
            if between || taken {
                *removed = true;
                continue;
            }
            if r.from_uid == from {
                r.from_uid = into.into();
            }
            if r.to_uid == from {
                r.to_uid = into.into();
            }
        }
        Ok(())
    }

    async fn move_notes(&self, from: &str, into: &str) -> Result<(), AppError> {
        let mut notes = self.notes.lock().unwrap();
        let taken: Vec<(String, i64)> = notes
            .iter()
            .filter(|n| n.entry_uid == into)
            .map(|n| (n.lang.clone(), n.chapter))
            .collect();
        for n in notes.iter_mut().filter(|n| n.entry_uid == from) {
            if !taken.contains(&(n.lang.clone(), n.chapter)) {
                n.entry_uid = into.into();
            }
        }
        Ok(())
    }

    async fn add_skip(&self, _novel_id: i64, key: &str, _at: i64) -> Result<(), AppError> {
        let mut skips = self.skips.lock().unwrap();
        if !skips.iter().any(|k| k == key) {
            skips.push(key.into());
        }
        Ok(())
    }
}

impl WikiBookSettings for FakeWikiRepo {
    async fn set_auto(&self, _novel_id: i64, auto: bool) -> Result<(), AppError> {
        *self.off.lock().unwrap() = !auto;
        Ok(())
    }

    async fn set_error(&self, _novel_id: i64, error: Option<&str>) -> Result<(), AppError> {
        *self.error.lock().unwrap() = error.map(str::to_string);
        Ok(())
    }
}

impl WikiUpgradeRepo for FakeWikiRepo {
    async fn wiki_books(&self) -> Result<Vec<i64>, AppError> {
        let any = !self.entries.lock().unwrap().is_empty();
        Ok(if any { vec![1] } else { vec![] })
    }

    async fn every_entry(&self) -> Result<Vec<(i64, WikiEntry)>, AppError> {
        let entries = self.entries.lock().unwrap();
        Ok(entries.iter().map(|(e, _)| (1, e.clone())).collect())
    }

    async fn chapter_titles(&self, _novel_id: i64) -> Result<HashSet<String>, AppError> {
        Ok(self
            .titles
            .iter()
            .map(|t| t.trim().to_lowercase())
            .collect())
    }

    async fn rename_entry(
        &self,
        uid: &str,
        name: &str,
        names: &BTreeMap<String, String>,
        aliases: &[String],
        at: i64,
    ) -> Result<bool, AppError> {
        let taken = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .any(|(e, _)| e.uid != uid && e.name == name);
        if !taken {
            self.edit_entry(uid, |e| {
                e.name = name.into();
                e.names = names.clone();
                e.aliases = aliases.to_vec();
                e.updated_at = at;
            });
        }
        Ok(!taken)
    }

    async fn set_relation_words(
        &self,
        uid: &str,
        kind: &str,
        labels: &BTreeMap<String, String>,
        note: &str,
    ) -> Result<bool, AppError> {
        let mut relations = self.relations.lock().unwrap();
        let Some(at) = relations.iter().position(|(r, _)| r.uid == uid) else {
            return Ok(false);
        };
        let r = relations[at].0.clone();
        let same = r.kind == kind && &r.labels == labels && r.note == note;
        let clash = relations.iter().any(|(o, _)| {
            o.uid != uid && o.from_uid == r.from_uid && o.to_uid == r.to_uid && o.kind == kind
        });
        if same || clash {
            return Ok(false);
        }
        let r = &mut relations[at].0;
        (r.kind, r.labels, r.note) = (kind.into(), labels.clone(), note.into());
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn removed_entries_hide_their_relations_but_stay_readable() {
        let repo = FakeWikiRepo::default()
            .with_entry("a", None)
            .with_entry("b", None)
            .with_relation("ab", "a", "b", None);
        assert_eq!(
            repo.remove_entries(&["a".into(), "z".into()], 0)
                .await
                .unwrap(),
            1
        );
        assert!(repo.relations(1).await.unwrap().is_empty());
        assert!(repo.entry("a").await.unwrap().is_some());
    }
}
