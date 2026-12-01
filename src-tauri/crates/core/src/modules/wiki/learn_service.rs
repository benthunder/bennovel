use super::entry_kind::kind_of;
use super::flows::learn_flow::{learn_flow, learn_json_flow};
use super::learn_input::learn_input;
use super::mentioned::mentioned;
use super::name_rules::{clean_list, kept_aliases, name_piece};
use super::noun_rules::{common_noun, proper_aliases, proper_noun, raw_alias, title_kind};
use super::relate::relate;
use super::tools::LearnAt;
use super::{
    names_in_vi, AiAnswer, AiEntry, AiRelation, ChapterFactsRepo, EntryFields, NewRelation,
    WikiEntry, WikiNote, WikiRepo, SHORT_ID, WIKI_LANG,
};
use crate::ai_kit::{Agent, AiError, Chat, FlowCtx};
use crate::shared::{now_ms, AppError};
use std::collections::BTreeMap;
use std::sync::Arc;

mod book_learning;
mod chapter_learning;

/// Writes what the AI found into a book's wiki, and reads the facts translations kept.
pub struct WikiLearnService<R: WikiRepo, F: ChapterFactsRepo> {
    repo: R,
    facts: F,
}

impl<R: WikiRepo, F: ChapterFactsRepo> WikiLearnService<R, F> {
    pub fn new(repo: R, facts: F) -> Self {
        Self { repo, facts }
    }

    /// The book's live entries.
    pub async fn entries(&self, novel_id: i64) -> Result<Vec<WikiEntry>, AppError> {
        self.repo.entries(novel_id).await
    }

    /// Adds what the AI found about an entry: a new entry, or the new facts of a known
    /// one. The user's own entries only gain aliases and missing names; a removed one is
    /// left alone. Returns the entry's uid. A description written from a chapter is also
    /// kept as of that chapter.
    pub async fn upsert(
        &self,
        novel_id: i64,
        lang: &str,
        chapter: Option<i64>,
        mut item: AiEntry,
    ) -> Result<Option<String>, AppError> {
        if lang == WIKI_LANG && !item.summary.trim().is_empty() {
            item.summary = names_in_vi(&self.repo.entries(novel_id).await?, &item.summary);
        }
        let summary = item.summary.trim().to_string();
        let uid = self.upsert_entry(novel_id, lang, chapter, item).await?;
        if let (Some(uid), Some(chapter)) = (&uid, chapter) {
            let kept = self.repo.entry(uid).await?;
            let kept = kept.and_then(|(_, e)| e.summaries.get(lang).cloned());
            if !summary.is_empty() && kept.as_deref() == Some(summary.as_str()) {
                let note = WikiNote {
                    entry_uid: uid.clone(),
                    lang: lang.into(),
                    chapter,
                    summary,
                };
                self.repo.put_note(&note).await?;
            }
        }
        Ok(uid)
    }

    /// Records a relation the AI found, by original names. The inner error is the
    /// reason, for the model.
    pub async fn relate(
        &self,
        novel_id: i64,
        lang: &str,
        chapter: Option<i64>,
        item: &AiRelation,
    ) -> Result<Result<String, &'static str>, AppError> {
        let from = self.repo.entry_by_name(novel_id, &item.from).await?;
        let to = self.repo.entry_by_name(novel_id, &item.to).await?;
        let (Some((from, false)), Some((to, false))) = (from, to) else {
            return Ok(Err("add both entries with wiki_upsert first"));
        };
        if from.uid == to.uid || item.relation.trim().is_empty() {
            return Ok(Err("a relation needs two different entries and a relation"));
        }
        let note = match lang == WIKI_LANG {
            true => names_in_vi(&self.repo.entries(novel_id).await?, &item.note),
            false => item.note.clone(),
        };
        let ask = NewRelation {
            novel_id,
            from_uid: from.uid,
            to_uid: to.uid,
            kind: item.relation.clone(),
            labels: BTreeMap::new(),
            note,
            first_chapter: chapter,
        };
        Ok(relate(&self.repo, ask, lang, false)
            .await?
            .ok_or("the user removed this relation"))
    }

    async fn upsert_entry(
        &self,
        novel_id: i64,
        lang: &str,
        chapter: Option<i64>,
        mut item: AiEntry,
    ) -> Result<Option<String>, AppError> {
        let mut name = item.name.trim().to_string();
        // The AI said it is a common noun: never an entry, nor a new name of a known one.
        if name.is_empty() || item.noun.trim().eq_ignore_ascii_case("common") {
            return Ok(None);
        }
        item.aliases = proper_aliases(std::mem::take(&mut item.aliases));
        // A Vietnamese name given as the original of a book that is not Vietnamese takes
        // its original from the other names, and becomes the translation.
        if let Some(raw) = raw_alias(&name, &item.aliases).map(str::to_string) {
            if self.repo.book_lang(novel_id).await? != "vi" {
                if item.translated.trim().is_empty() {
                    item.translated = name.clone();
                }
                item.aliases.retain(|a| a.trim() != raw);
                item.aliases.push(name.clone());
                item.name = raw.clone();
                name = raw;
            }
        }
        let known = match self.repo.entry_by_name(novel_id, &name).await? {
            Some(found) => Some(found),
            None => match self.entry_by_id(novel_id, &item).await? {
                Some(e) => Some((e, false)),
                None => self.same_entry(novel_id, &item).await?,
            },
        };
        match known {
            Some((_, true)) => Ok(None),
            Some((e, false)) => self.update_known(e, lang, &name, item).await.map(Some),
            None => self.insert_new(novel_id, lang, chapter, name, item).await,
        }
    }

    /// The live entry whose `#id` the AI gave, when exactly one has it and its kind
    /// agrees: the AI, not the spelling, says a new name is that entry.
    async fn entry_by_id(
        &self,
        novel_id: i64,
        item: &AiEntry,
    ) -> Result<Option<WikiEntry>, AppError> {
        let id = item.short_id();
        if id.chars().count() < SHORT_ID {
            return Ok(None);
        }
        let mut found = self
            .repo
            .entries(novel_id)
            .await?
            .into_iter()
            .filter(|e| e.uid.starts_with(id));
        let (Some(e), None) = (found.next(), found.next()) else {
            return Ok(None);
        };
        let kind_agrees = item.kind.trim().is_empty() || kind_of(&item.kind) == e.kind;
        Ok(kind_agrees.then_some(e))
    }

    /// The live entry an item stands for when its own name is new: one with any of its
    /// aliases as name or alias. Only the source side decides.
    async fn same_entry(
        &self,
        novel_id: i64,
        item: &AiEntry,
    ) -> Result<Option<(WikiEntry, bool)>, AppError> {
        let full = [item.name.as_str(), item.translated.as_str()];
        for alias in &item.aliases {
            // One word of its own name ("Minh" of "Cố Tông Minh") names many others too.
            if alias.trim().chars().count() < 2 || name_piece(alias, full) {
                continue;
            }
            if let Some(found @ (_, false)) = self.repo.entry_by_name(novel_id, alias).await? {
                // A sect is not the character one of its other names is also written for.
                if !item.kind.trim().is_empty() && kind_of(&item.kind) != found.0.kind {
                    continue;
                }
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    async fn update_known(
        &self,
        e: WikiEntry,
        lang: &str,
        name: &str,
        mut item: AiEntry,
    ) -> Result<String, AppError> {
        let translated = item.translated.trim().to_string();
        let mut names = e.names.clone();
        let mut aliases = e.aliases.clone();
        aliases.append(&mut item.aliases);
        if name != e.name {
            aliases.push(name.to_string());
        }
        let aliases = clean_list(aliases, &e.name);
        let mine = e.source == "user";
        // A name keeps its first translation, so later parts write it the same way.
        if !translated.is_empty() && !names.contains_key(lang) && !common_noun(&translated) {
            names.insert(lang.to_string(), translated);
        }
        let mut summaries = e.summaries.clone();
        let summary = item.summary.trim();
        if !summary.is_empty() && (!mine || !summaries.contains_key(lang)) {
            summaries.insert(lang.to_string(), summary.to_string());
        }
        let kind = match mine || item.kind.trim().is_empty() {
            true => e.kind.clone(),
            false => kind_of(&item.kind).to_string(),
        };
        let rank = match (kind == "level", mine) {
            (false, _) => None,
            (true, true) => e.rank.or(item.rank),
            (true, false) => item.rank.or(e.rank),
        };
        // The user's own values stay; the AI only fills what is missing.
        let new_meta = std::mem::take(&mut item.meta);
        let meta = match mine {
            true => new_meta.merged(e.meta.clone()),
            false => e.meta.clone().merged(new_meta),
        }
        .for_kind(&kind);
        let changed = names != e.names
            || aliases != e.aliases
            || summaries != e.summaries
            || kind != e.kind
            || rank != e.rank
            || meta != e.meta;
        if changed {
            let fields = EntryFields {
                aliases: kept_aliases(&aliases, &e.name, &names, &e.blocked),
                kind,
                name: e.name.clone(),
                names,
                summaries,
                rank,
                meta,
                source: e.source.clone(),
            };
            self.repo.update_entry(&e.uid, &fields, now_ms()).await?;
        }
        Ok(e.uid)
    }

    async fn insert_new(
        &self,
        novel_id: i64,
        lang: &str,
        chapter: Option<i64>,
        name: String,
        item: AiEntry,
    ) -> Result<Option<String>, AppError> {
        let translated = item.translated.trim().to_string();
        // A common noun ("núi", "the sect", "linh khí") is not kept as an entry.
        if !proper_noun(&name, &translated) {
            return Ok(None);
        }
        let kind = kind_of(&item.kind);
        // Nor is a chapter's title ("Chapter 350", then "Those Who Leave Must Return").
        if title_kind(kind) && self.repo.is_chapter_title(novel_id, &name).await? {
            return Ok(None);
        }
        let mut names = BTreeMap::new();
        if !translated.is_empty() {
            names.insert(lang.to_string(), translated);
        }
        let mut summaries = BTreeMap::new();
        if !item.summary.trim().is_empty() {
            summaries.insert(lang.to_string(), item.summary.trim().to_string());
        }
        let aliases = clean_list(item.aliases, &name);
        let fields = EntryFields {
            aliases: kept_aliases(&aliases, &name, &names, &[]),
            kind: kind.to_string(),
            names,
            summaries,
            rank: item.rank.filter(|_| kind == "level"),
            meta: item.meta.for_kind(kind),
            source: "ai".into(),
            name,
        };
        let uid = self
            .repo
            .insert_entry(novel_id, &fields, chapter, now_ms())
            .await?;
        Ok(Some(uid))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(super) use crate::modules::wiki::{WikiBookSettings, WikiEntryStore, WikiReader};
    pub(super) use crate::testing::{FakeChapterFactsRepo, FakeChat, FakeWikiRepo, FnChat};
    pub(super) use serde_json::json;

    pub(super) fn ai(name: &str, kind: &str, translated: &str, aliases: &[&str]) -> AiEntry {
        AiEntry {
            name: name.into(),
            noun: "proper".into(),
            kind: kind.into(),
            translated: translated.into(),
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
            summary: String::new(),
            ..Default::default()
        }
    }

    pub(super) fn rel(from: &str, to: &str, relation: &str) -> AiRelation {
        AiRelation {
            from: from.into(),
            to: to.into(),
            relation: relation.into(),
            note: String::new(),
        }
    }

    pub(super) fn service(
        repo: FakeWikiRepo,
    ) -> WikiLearnService<FakeWikiRepo, FakeChapterFactsRepo> {
        WikiLearnService::new(repo, FakeChapterFactsRepo::default())
    }

    pub(super) async fn only(
        s: &WikiLearnService<FakeWikiRepo, FakeChapterFactsRepo>,
    ) -> WikiEntry {
        let mut all = s.repo.entries(1).await.unwrap();
        assert_eq!(all.len(), 1);
        all.remove(0)
    }

    #[tokio::test]
    async fn common_nouns_never_enter_the_wiki() {
        let s = service(FakeWikiRepo::default());
        let road = AiEntry {
            noun: "common".into(),
            ..ai("Đường", "place", "Đường", &[])
        };
        assert_eq!(s.upsert(1, "vi", Some(1), road).await.unwrap(), None);
        let road = ai("路", "place", "đường", &[]);
        assert_eq!(s.upsert(1, "vi", Some(1), road).await.unwrap(), None);
        let ninh = ai(
            "宁姚",
            "character",
            "Ninh Diêu",
            &["tên này", "她", "Tiểu Ninh"],
        );
        s.upsert(1, "vi", Some(1), ninh).await.unwrap().unwrap();
        let later = ai("宁姚", "character", "", &["hắn", "the old man"]);
        s.upsert(1, "vi", Some(2), later).await.unwrap();
        let e = only(&s).await;
        assert_eq!(
            (e.aliases, e.first_chapter),
            (vec!["Tiểu Ninh".into()], Some(1))
        );
    }

    #[tokio::test]
    async fn the_users_words_win_and_removals_stay() {
        let mine = WikiEntry {
            uid: "u".into(),
            kind: "character".into(),
            name: "林动".into(),
            names: BTreeMap::from([("vi".into(), "Lâm Động".into())]),
            summaries: BTreeMap::from([("vi".into(), "Viết bởi tôi.".into())]),
            source: "user".into(),
            ..Default::default()
        };
        let s = service(FakeWikiRepo::default().with(mine));
        let item = |translated: &str| AiEntry {
            summary: "AI summary".into(),
            ..ai("林动", "item", translated, &["小动"])
        };
        s.upsert(1, "vi", Some(2), item("Lâm Đông")).await.unwrap();
        s.upsert(1, "en", Some(2), item("Lin Dong")).await.unwrap();
        let e = only(&s).await;
        assert_eq!(e.summaries["vi"], "Viết bởi tôi.");
        assert_eq!(e.summaries["en"], "AI summary");
        assert_eq!(
            (e.kind.as_str(), e.names["vi"].as_str()),
            ("character", "Lâm Động")
        );
        assert_eq!(
            (e.names["en"].as_str(), e.aliases.clone()),
            ("Lin Dong", vec!["小动".into()])
        );
        s.repo.remove_entries(&["u".into()], 0).await.unwrap();
        assert_eq!(s.upsert(1, "vi", None, item("x")).await.unwrap(), None);
    }

    #[tokio::test]
    async fn an_alias_finds_the_known_entry_of_the_same_kind() {
        let s = service(FakeWikiRepo::default().with_entry("Lin", None));
        let nick = ai("Bé Lin", "character", "", &["Lin Er"]);
        assert_eq!(
            s.upsert(1, "vi", None, nick).await.unwrap(),
            Some("Lin".into())
        );
        assert!(only(&s).await.aliases.contains(&"Bé Lin".to_string()));
        let sect = ai("Lin Môn", "faction", "", &["Lin Er"]);
        assert_ne!(
            s.upsert(1, "vi", None, sect).await.unwrap(),
            Some("Lin".into())
        );
    }

    #[tokio::test]
    async fn the_id_the_ai_gives_links_a_new_name_to_that_entry() {
        use crate::testing::wiki_entry;
        let s = service(
            FakeWikiRepo::default()
                .with(wiki_entry("aaaa1111x", "character", "林东", "Lâm Đông"))
                .with(wiki_entry("bbbb2222x", "character", "林冬", "Lâm Đông")),
        );
        let with_id = |name: &str, kind: &str, id: &str| AiEntry {
            id: id.into(),
            ..ai(name, kind, "", &[])
        };
        // The AI says "东哥" is #bbbb2222: it joins that one, not the other "Lâm Đông".
        let got = s
            .upsert(1, "vi", None, with_id("东哥", "character", "#bbbb2222"))
            .await;
        assert_eq!(got.unwrap(), Some("bbbb2222x".into()));
        let (_, e) = s.repo.entry("bbbb2222x").await.unwrap().unwrap();
        assert!(e.aliases.contains(&"东哥".to_string()));
        // A short, unknown or other-kind id is a new entry.
        for (name, kind, id) in [
            ("甲", "character", "bbbb"),
            ("乙", "character", "cccc3333"),
            ("丙", "place", "aaaa1111"),
        ] {
            let uid = s
                .upsert(1, "vi", None, with_id(name, kind, id))
                .await
                .unwrap();
            assert!(
                !matches!(uid.as_deref(), Some("aaaa1111x" | "bbbb2222x")),
                "{name}"
            );
        }
    }

    #[tokio::test]
    async fn a_vietnamese_name_in_a_foreign_book_becomes_the_translation() {
        let s = service(FakeWikiRepo::default().in_lang("ko"));
        let item = ai("Tuyết Huy", "character", "", &["Seol-Hwi"]);
        s.upsert(1, "vi", None, item).await.unwrap();
        let e = only(&s).await;
        assert_eq!(
            (e.name.as_str(), e.names["vi"].as_str()),
            ("Seol-Hwi", "Tuyết Huy")
        );
    }

    #[tokio::test]
    async fn a_chapter_title_is_not_a_term() {
        let s = service(FakeWikiRepo::default().with_title("Those Who Return"));
        let item = ai("Those Who Return", "term", "", &[]);
        assert_eq!(s.upsert(1, "vi", None, item).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_description_is_kept_as_of_its_chapter() {
        let s = service(FakeWikiRepo::default());
        let item = AiEntry {
            summary: "Một kiếm khách.".into(),
            ..ai("Lin", "character", "Lâm", &[])
        };
        let uid = s.upsert(1, "vi", Some(4), item).await.unwrap().unwrap();
        let notes = s.repo.notes(1).await.unwrap();
        assert_eq!(
            (notes[0].entry_uid.as_str(), notes[0].chapter),
            (uid.as_str(), 4)
        );
    }

    #[tokio::test]
    async fn relations_need_both_live_entries() {
        let s = service(
            FakeWikiRepo::default()
                .with_entry("a", None)
                .with_entry("b", None),
        );
        let missing = s.relate(1, "vi", None, &rel("a", "z", "friend_of")).await;
        assert!(missing.unwrap().is_err());
        let same = s
            .relate(1, "vi", None, &rel("a", "Lin Er", "friend_of"))
            .await;
        assert!(same.unwrap().is_err());
        let ok = s
            .relate(1, "vi", Some(2), &rel("a", "b", "friend_of"))
            .await;
        assert!(ok.unwrap().is_ok());
        assert_eq!(s.repo.relations(1).await.unwrap()[0].first_chapter, Some(2));
    }
}
