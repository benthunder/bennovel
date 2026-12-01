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
    WikiEntry, WikiNote, WikiRepo, WIKI_LANG,
};
use crate::ai_kit::{Agent, AiError, Chat, FlowCtx};
use crate::shared::{now_ms, AppError};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Writes what the AI found into a book's wiki, and reads the facts translations kept.
pub struct WikiLearnService<R: WikiRepo, F: ChapterFactsRepo> {
    repo: R,
    facts: F,
}

impl<R: WikiRepo, F: ChapterFactsRepo> WikiLearnService<R, F> {
    pub fn new(repo: R, facts: F) -> Self {
        Self { repo, facts }
    }

    /// Turns the book's wiki learning on or off; turned on, the facts kept so far go in
    /// now. Returns the changes made.
    pub async fn set_auto(&self, novel_id: i64, auto: bool) -> Result<usize, AppError> {
        self.repo.set_auto(novel_id, auto).await?;
        match auto {
            true => self.learn_kept(novel_id).await,
            false => Ok(0),
        }
    }

    /// Whether translating the book updates its wiki.
    pub async fn learns(&self, novel_id: i64) -> Result<bool, AppError> {
        Ok(self.repo.state(novel_id).await?.0)
    }

    /// Keeps (or clears) the book's last learning error, for its wiki screen.
    pub async fn note_error(&self, novel_id: i64, error: Option<&str>) -> Result<(), AppError> {
        self.repo.set_error(novel_id, error).await
    }

    /// For every book whose wiki learns, the facts kept for chapters not read yet.
    /// Returns (book, changes) per book done; a book's failure is kept for its screen.
    pub async fn learn_pending(&self) -> Result<Vec<(i64, usize)>, AppError> {
        let mut done = Vec::new();
        for novel_id in self.facts.pending_books().await? {
            if !self.repo.state(novel_id).await?.0 {
                continue;
            }
            match self.learn_kept(novel_id).await {
                Ok(n) => {
                    self.repo.set_error(novel_id, None).await?;
                    done.push((novel_id, n));
                }
                Err(e) => self.repo.set_error(novel_id, Some(&e.to_string())).await?,
            }
        }
        Ok(done)
    }

    /// Fills the wiki from the facts kept for the book's chapters not read yet, in
    /// reading order, with no request; returns the changes made.
    pub async fn learn_kept(&self, novel_id: i64) -> Result<usize, AppError> {
        let mut changes = 0;
        for kept in self.facts.kept(novel_id).await? {
            let found = self
                .learn_found(novel_id, kept.chapter_id, &kept.lang, &kept.found)
                .await?;
            changes += found.unwrap_or(0);
        }
        Ok(changes)
    }

    /// Puts in the wiki what a chapter's translation found. None when nothing in
    /// `found` reads as an answer, so the chapter is learnt another way.
    pub async fn learn_found(
        &self,
        novel_id: i64,
        chapter_id: i64,
        lang: &str,
        found: &[String],
    ) -> Result<Option<usize>, AppError> {
        let answers: Vec<AiAnswer> = found.iter().filter_map(|f| AiAnswer::parse(f)).collect();
        if answers.is_empty() {
            return Ok(None);
        }
        if self.facts.learnt(chapter_id).await? {
            return Ok(Some(0));
        }
        let chapter = self.facts.chapter_number(chapter_id).await?;
        // All entries first, so a relation can name an entry from a later part.
        let (entries, relations): (Vec<_>, Vec<_>) = answers
            .into_iter()
            .map(|a| (a.entries, a.relations))
            .unzip();
        let mut changes = 0;
        for item in entries.into_iter().flatten() {
            if self.upsert(novel_id, lang, chapter, item).await?.is_some() {
                changes += 1;
            }
        }
        for item in relations.iter().flatten() {
            if self.relate(novel_id, lang, chapter, item).await?.is_ok() {
                changes += 1;
            }
        }
        self.facts.mark_learnt(chapter_id, now_ms()).await?;
        Ok(Some(changes))
    }

    /// The book's live entries.
    pub async fn entries(&self, novel_id: i64) -> Result<Vec<WikiEntry>, AppError> {
        self.repo.entries(novel_id).await
    }

    /// A translated chapter into the wiki: from what its requests found when there is
    /// something (`learn_found`), else read on its own (`learn_chapter`). Nothing when
    /// the book's wiki does not learn.
    #[allow(clippy::too_many_arguments)]
    pub async fn learn_translated(
        self: &Arc<Self>,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        chapter_id: i64,
        lang: &str,
        genre: &str,
        text: (&str, &str),
        found: &[String],
    ) -> Result<usize, AppError>
    where
        R: 'static,
        F: 'static,
    {
        if !self.repo.state(novel_id).await?.0 {
            return Ok(0);
        }
        match self.learn_found(novel_id, chapter_id, lang, found).await? {
            Some(n) => Ok(n),
            None => {
                self.learn_chapter(llm, novel_id, chapter_id, lang, genre, text)
                    .await
            }
        }
    }

    /// Reads one translated chapter (`text`: original, translation) into the wiki with
    /// the wiki's tools, or as JSON when the model takes none; once per chapter.
    /// Returns the changes made.
    pub async fn learn_chapter(
        self: &Arc<Self>,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        chapter_id: i64,
        lang: &str,
        genre: &str,
        (original, translated): (&str, &str),
    ) -> Result<usize, AppError>
    where
        R: 'static,
        F: 'static,
    {
        if self.facts.learnt(chapter_id).await? || original.trim().is_empty() {
            return Ok(0);
        }
        let chapter = self.facts.chapter_number(chapter_id).await?;
        let known = mentioned(self.repo.entries(novel_id).await?, original);
        let input = learn_input(&known, lang, original, translated);
        let at = LearnAt {
            novel_id,
            lang: lang.to_string(),
            chapter,
        };
        let mut ctx = FlowCtx::new().with("input", input.clone());
        let flow = learn_flow(llm.clone(), self.clone(), at.clone(), genre);
        let changes = match flow.run(&mut ctx).await {
            // A model that answers in JSON instead of calling the tools still counts.
            Ok(()) => LearnAt::changes(&ctx) + self.apply_answer(&at, ctx.str("reply")?).await?,
            Err(e) if Agent::ran_out(&e) => LearnAt::changes(&ctx),
            Err(AppError::Ai(e)) if e.refuses_tools() && !LearnAt::was_called(&ctx) => {
                let mut ctx = FlowCtx::new().with("input", input);
                let reply = match learn_json_flow(llm, lang, genre).run(&mut ctx).await {
                    Ok(()) => ctx.str("reply")?.to_string(),
                    Err(AppError::Ai(AiError::Truncated(text))) => text,
                    Err(e) => return Err(e),
                };
                self.apply_answer(&at, &reply).await?
            }
            Err(e) => return Err(e),
        };
        self.facts.mark_learnt(chapter_id, now_ms()).await?;
        Ok(changes)
    }

    /// Puts what one part of a chapter found (its `process_wiki` call, or the facts
    /// after its text) in the wiki right away, in the wiki's language, so the parts and
    /// chapters after it find those names. Nothing when the book's wiki does not learn.
    /// The names table is the caller's to bring up to date.
    pub async fn learn_part(
        &self,
        novel_id: i64,
        chapter_id: i64,
        facts: &str,
    ) -> Result<usize, AppError> {
        if !self.repo.state(novel_id).await?.0 {
            return Ok(0);
        }
        let at = LearnAt {
            novel_id,
            lang: WIKI_LANG.to_string(),
            chapter: self.facts.chapter_number(chapter_id).await?,
        };
        self.apply_answer(&at, facts).await
    }

    /// Keeps what the translation requests found in a chapter, for when the wiki learns.
    pub async fn keep_found(&self, chapter_id: i64, found: &[String]) -> Result<(), AppError> {
        if found.is_empty() {
            return Ok(());
        }
        self.facts
            .keep(chapter_id, WIKI_LANG, found, now_ms())
            .await
    }

    /// The names a chapter's parts wrote differently from the wiki: (as written, as the
    /// wiki keeps it), for the entries the parts named by their own name. Two parts that
    /// ran at the same time may each have translated a new name their own way; the first
    /// one kept wins and the chapter is made to agree with it. A pair where one name
    /// holds the other ("Lâm" and "Lâm Động") is left alone.
    pub async fn settled_names(
        &self,
        novel_id: i64,
        found: &[String],
    ) -> Result<Vec<(String, String)>, AppError> {
        let mut out: Vec<(String, String)> = Vec::new();
        for answer in found.iter().filter_map(|f| AiAnswer::parse(f)) {
            for item in answer.entries {
                let (name, written) = (item.name.trim(), item.translated.trim());
                if name.is_empty() || written.chars().count() < 2 {
                    continue;
                }
                let Some((e, false)) = self.repo.entry_by_name(novel_id, name).await? else {
                    continue;
                };
                let Some(kept) = e.names.get(WIKI_LANG).map(|k| k.trim()) else {
                    continue;
                };
                let differs = e.name == name
                    && !kept.is_empty()
                    && !kept.contains(written)
                    && !written.contains(kept);
                if differs && !out.iter().any(|(w, _)| w == written) {
                    out.push((written.to_string(), kept.to_string()));
                }
            }
        }
        Ok(out)
    }

    /// Writes an answer's entries, then its relations; returns the changes made.
    async fn apply_answer(&self, at: &LearnAt, reply: &str) -> Result<usize, AppError> {
        let Some(answer) = AiAnswer::parse(reply) else {
            return Ok(0);
        };
        let mut changes = 0;
        for item in answer.entries {
            if self
                .upsert(at.novel_id, &at.lang, at.chapter, item)
                .await?
                .is_some()
            {
                changes += 1;
            }
        }
        for item in &answer.relations {
            if self
                .relate(at.novel_id, &at.lang, at.chapter, item)
                .await?
                .is_ok()
            {
                changes += 1;
            }
        }
        Ok(changes)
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
            None => self.same_entry(novel_id, &item).await?,
        };
        match known {
            Some((_, true)) => Ok(None),
            Some((e, false)) => self.update_known(e, lang, &name, item).await.map(Some),
            None => self.insert_new(novel_id, lang, chapter, name, item).await,
        }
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
mod tests {
    use super::*;
    use crate::modules::wiki::{WikiBookSettings, WikiEntryStore, WikiReader};
    use crate::testing::{FakeChapterFactsRepo, FakeChat, FakeWikiRepo, FnChat};
    use serde_json::json;

    fn ai(name: &str, kind: &str, translated: &str, aliases: &[&str]) -> AiEntry {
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

    fn rel(from: &str, to: &str, relation: &str) -> AiRelation {
        AiRelation {
            from: from.into(),
            to: to.into(),
            relation: relation.into(),
            note: String::new(),
        }
    }

    fn service(repo: FakeWikiRepo) -> WikiLearnService<FakeWikiRepo, FakeChapterFactsRepo> {
        WikiLearnService::new(repo, FakeChapterFactsRepo::default())
    }

    async fn only(s: &WikiLearnService<FakeWikiRepo, FakeChapterFactsRepo>) -> WikiEntry {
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

    #[tokio::test]
    async fn learns_the_kept_facts_once_entries_before_relations() {
        let facts = FakeChapterFactsRepo::default()
            .with_facts(
                3,
                "vi",
                &[
                    r#"{"relations":[{"from":"Lin","to":"Mo","relation":"friend_of"}]}"#,
                    r#"x {"entries":[{"name":"Lin","kind":"character"},{"name":"Mo","kind":"character"}]}"#,
                ],
            )
            .with_facts(4, "vi", &["no json"]);
        let s = WikiLearnService::new(FakeWikiRepo::default(), facts);
        assert_eq!(s.learn_pending().await.unwrap(), vec![(1, 3)]);
        assert_eq!(s.facts.learnt_chapters(), vec![3]);
        assert_eq!(s.repo.relations(1).await.unwrap().len(), 1);
        assert_eq!(s.learn_kept(1).await.unwrap(), 0);
        assert_eq!(s.repo.error(), None);
    }

    #[tokio::test]
    async fn turning_learning_on_reads_the_kept_facts_and_off_skips_the_book() {
        let facts = FakeChapterFactsRepo::default().with_facts(
            2,
            "vi",
            &[r#"{"entries":[{"name":"Lin","kind":"character"}]}"#],
        );
        let s = WikiLearnService::new(FakeWikiRepo::default(), facts);
        assert_eq!(s.set_auto(1, false).await.unwrap(), 0);
        assert!(s.learn_pending().await.unwrap().is_empty());
        assert_eq!(s.set_auto(1, true).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn found_facts_without_json_are_learnt_another_way() {
        let s = service(FakeWikiRepo::default());
        assert_eq!(
            s.learn_found(1, 1, "vi", &["plain".into()]).await.unwrap(),
            None
        );
    }

    fn shared() -> Arc<WikiLearnService<FakeWikiRepo, FakeChapterFactsRepo>> {
        Arc::new(service(FakeWikiRepo::default()))
    }

    const TEXT: (&str, &str) = ("林动 来到 道宗。", "Lâm Động đến Đạo Tông.");

    #[tokio::test]
    async fn learns_a_chapter_through_tool_calls_once() {
        let s = shared();
        let llm = Arc::new(FakeChat::new(vec![
            FakeChat::tool_call("wiki_search", json!({ "query": "林动" })),
            FakeChat::tool_calls(&[
                (
                    "wiki_upsert",
                    json!({ "name": "林动", "kind": "character", "translated": "Lâm Động" }),
                ),
                (
                    "wiki_upsert",
                    json!({ "name": "道宗", "kind": "faction", "translated": "Đạo Tông" }),
                ),
                (
                    "wiki_relate",
                    json!({ "from": "林动", "to": "道宗", "relation": "đệ tử của" }),
                ),
                (
                    "wiki_relate",
                    json!({ "from": "林动", "to": "nobody", "relation": "x" }),
                ),
            ]),
            json!("DONE"),
        ]));
        let n = s
            .learn_chapter(llm.clone(), 1, 10, "vi", "", TEXT)
            .await
            .unwrap();
        assert_eq!(n, 3);
        let lin = s.repo.entry_by_name(1, "林动").await.unwrap().unwrap().0;
        assert_eq!(
            (lin.names["vi"].as_str(), lin.first_chapter),
            ("Lâm Động", Some(10))
        );
        assert_eq!(s.repo.relations(1).await.unwrap()[0].kind, "disciple_of");
        let last = llm.calls().pop().unwrap();
        let tools: Vec<_> = last
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "tool")
            .collect();
        assert_eq!(tools.len(), 5);
        assert!(tools[4]["content"]
            .as_str()
            .unwrap()
            .contains("wiki_upsert first"));
        assert_eq!(s.facts.learnt_chapters(), vec![10]);
        let again = Arc::new(FakeChat::new(vec![]));
        assert_eq!(
            s.learn_chapter(again, 1, 10, "vi", "", TEXT).await.unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn a_model_without_tools_answers_in_json() {
        let s = shared();
        let llm = Arc::new(FnChat::new(|_, _| {
            Ok(r#"{"entries":[{"name":"林动","kind":"character"},{"name":"道宗","kind":"faction"}],"relations":[{"from":"林动","to":"道宗","relation":"disciple_of"}]}"#.into())
        }));
        let n = s.learn_chapter(llm, 1, 3, "vi", "", TEXT).await.unwrap();
        assert_eq!(n, 3);
        assert_eq!(s.facts.learnt_chapters(), vec![3]);
    }

    #[tokio::test]
    async fn a_translated_chapter_uses_its_found_facts_and_skips_a_book_that_does_not_learn() {
        let s = shared();
        let llm = Arc::new(FakeChat::new(vec![]));
        let found = [r#"{"entries":[{"name":"林动","kind":"character"}]}"#.to_string()];
        let n = s
            .learn_translated(llm.clone(), 1, 2, "vi", "", TEXT, &found)
            .await
            .unwrap();
        assert_eq!((n, llm.calls().len()), (1, 0));
        s.repo.set_auto(1, false).await.unwrap();
        let n = s
            .learn_translated(llm, 1, 4, "vi", "", TEXT, &[])
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn a_part_keeps_a_names_first_translation() {
        let s = shared();
        let part = |vi: &str| {
            format!(r#"{{"entries":[{{"name":"林动","kind":"character","translated":"{vi}"}}]}}"#)
        };
        assert_eq!(s.learn_part(1, 1, &part("Lâm Động")).await.unwrap(), 1);
        s.learn_part(1, 2, &part("Lâm Đông")).await.unwrap();
        assert_eq!(only(&s).await.names["vi"], "Lâm Động");
        s.repo.set_auto(1, false).await.unwrap();
        assert_eq!(s.learn_part(1, 3, &part("x")).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn keeps_found_facts_and_settles_a_name_written_two_ways() {
        let s = WikiLearnService::new(FakeWikiRepo::default(), FakeChapterFactsRepo::default());
        let first =
            r#"{"entries": [{"name": "地魔", "kind": "character", "translated": "Địa Ma"}]}"#;
        let other =
            r#"{"entries": [{"name": "地魔", "kind": "character", "translated": "Quỷ Đất"}]}"#;
        assert_eq!(s.learn_part(1, 3, first).await.unwrap(), 1);
        s.learn_part(1, 3, other).await.unwrap();
        assert_eq!(s.entries(1).await.unwrap()[0].names["vi"], "Địa Ma");
        let pairs = s.settled_names(1, &[other.to_string()]).await.unwrap();
        assert_eq!(pairs, vec![("Quỷ Đất".to_string(), "Địa Ma".to_string())]);
        assert!(s
            .settled_names(1, &[first.to_string()])
            .await
            .unwrap()
            .is_empty());

        s.keep_found(3, &[]).await.unwrap();
        assert!(s.facts.kept(1).await.unwrap().is_empty());
        s.keep_found(3, &[first.to_string()]).await.unwrap();
        assert_eq!(
            s.facts.kept(1).await.unwrap()[0].found,
            vec![first.to_string()]
        );
    }

    #[tokio::test]
    async fn notes_the_book_s_learning_state_and_error() {
        let repo = FakeWikiRepo::default();
        let s = WikiLearnService::new(repo, FakeChapterFactsRepo::default());
        assert!(s.learns(1).await.unwrap());
        s.set_auto(1, false).await.unwrap();
        assert!(!s.learns(1).await.unwrap());
        s.note_error(1, Some("boom")).await.unwrap();
        assert_eq!(s.repo.error(), Some("boom".into()));
    }
}
