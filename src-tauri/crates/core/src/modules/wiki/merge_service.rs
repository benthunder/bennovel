use super::flows::merge_flow::ask_block;
use super::load_entry_merge::load_entry_merge;
use super::load_records::load_records;
use super::merge_groups;
use super::merge_rules::{rule_ok, rules_for, safe_find};
use super::merge_sets;
use super::name_rules::{clean_list, kept_aliases};
use super::store_user_entry::store_user_entry;
use super::{
    skip_key, AllowedMerge, ChapterFactsRepo, EntryFields, EntryMerge, MergeApplied, MergeGroup,
    MergeGroupPick, MergePick, MergeRecords, MergeSuggestion, NameIndex, RawName,
    TranslationRewriter, WikiEntry, WikiEntryInput, WikiRepo, WIKI_LANG,
};
use crate::ai_kit::Chat;
use crate::modules::replace_rules::Rule;
use crate::shared::{now_ms, AppError};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Two names closer than this (cosine distance) are the same original, written another
/// way (case, marks, hyphens).
const SAME: f32 = 0.06;

/// Entries linked many to one (union-find): each set is kept as one entry.
#[derive(Default)]
struct Sets {
    parent: HashMap<String, String>,
}

impl Sets {
    fn root(&mut self, u: &str) -> String {
        let mut r = u.to_string();
        while let Some(n) = self.parent.get(&r).filter(|n| **n != r) {
            r = n.clone();
        }
        self.parent.insert(u.to_string(), r.clone());
        r
    }

    fn link(&mut self, a: &str, b: &str) {
        let (ra, rb) = (self.root(a), self.root(b));
        if ra != rb {
            let (hi, lo) = if ra > rb { (ra, rb) } else { (rb, ra) };
            self.parent.insert(hi, lo);
        }
    }

    /// The linked sets, each by its root.
    fn all(mut self) -> Vec<Vec<String>> {
        let mut sets: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let uids: Vec<String> = self.parent.keys().cloned().collect();
        for u in uids {
            let r = self.root(&u);
            sets.entry(r).or_default().push(u);
        }
        sets.into_values().collect()
    }
}

/// Merging wiki entries that are one person, place or thing written two ways.
pub struct WikiMergeService<R, F, N, T>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    repo: R,
    facts: F,
    names: N,
    rewriter: T,
}

impl<R, F, N, T> WikiMergeService<R, F, N, T>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    pub fn new(repo: R, facts: F, names: N, rewriter: T) -> Self {
        Self {
            repo,
            facts,
            names,
            rewriter,
        }
    }

    pub fn repo(&self) -> &R {
        &self.repo
    }

    pub fn names(&self) -> &N {
        &self.names
    }

    /// The book's live entries that look like one, for the user to review.
    pub async fn suggest(&self, novel_id: i64) -> Result<Vec<MergeSuggestion>, AppError> {
        let all = self.repo.entries(novel_id).await?;
        let skips = self.repo.skips(novel_id).await?;
        Ok(merge_sets::suggest(&all, &skips))
    }

    /// Smart merge for one entry: the original names translated as its name, and the
    /// entries that look like it.
    pub async fn for_entry(&self, novel_id: i64, uid: &str) -> Result<EntryMerge, AppError> {
        load_entry_merge(&self.repo, &self.facts, novel_id, uid).await
    }

    /// The user allowed the merge found for an entry (`for_entry`): every entry of
    /// `from_uids` goes into `into_uid`, and the original names `raws` with no entry of
    /// their own become its aliases, their spellings written over with its name.
    pub async fn allow(
        &self,
        novel_id: i64,
        into_uid: &str,
        from_uids: &[String],
        raws: &[RawName],
    ) -> Result<AllowedMerge, AppError> {
        let picks: Vec<MergePick> = from_uids
            .iter()
            .filter(|u| u.as_str() != into_uid)
            .map(|u| MergePick {
                from_uid: u.clone(),
                into_uid: into_uid.to_string(),
            })
            .collect();
        let mut applied = self.apply(novel_id, &picks, &mut HashMap::new()).await?;
        let all = self.repo.entries(novel_id).await?;
        let into = all
            .iter()
            .find(|e| e.uid == into_uid)
            .cloned()
            .ok_or_else(|| invalid("wiki-entry-missing"))?;
        let to = into.shown().to_string();
        let taken = |name: &str| {
            all.iter().any(|o| {
                o.uid != into.uid
                    && (o.name.trim() == name || o.aliases.iter().any(|a| a.trim() == name))
            })
        };
        let mut aliases = into.aliases.clone();
        let mut rules: Vec<Rule> = Vec::new();
        let mut adopted = 0;
        for r in raws {
            let raw = r.raw.trim();
            if raw.is_empty() || taken(raw) {
                continue;
            }
            if raw != into.name.trim() && !aliases.iter().any(|a| a.trim() == raw) {
                aliases.push(raw.to_string());
                adopted += 1;
            }
            let tr = r.translated.trim();
            let other_name = all.iter().any(|o| o.uid != into.uid && o.shown() == tr);
            if !other_name
                && safe_find(tr, &to)
                && rule_ok(tr, &to)
                && !rules.iter().any(|x| x.find == tr)
            {
                rules.push(Rule {
                    find: tr.to_string(),
                    replace: to.clone(),
                });
            }
        }
        let entry = match aliases != into.aliases {
            true => {
                let input = WikiEntryInput {
                    uid: Some(into.uid.clone()),
                    kind: into.kind.clone(),
                    name: into.name.clone(),
                    names: into.names.clone(),
                    aliases,
                    summaries: into.summaries.clone(),
                    rank: into.rank,
                    meta: into.meta.clone(),
                };
                store_user_entry(&self.repo, novel_id, input).await?
            }
            false => into,
        };
        applied.rules += self.rewriter.rewrite(novel_id, &rules).await?;
        self.names.reindex(novel_id, WIKI_LANG).await?;
        Ok(AllowedMerge {
            entry,
            applied,
            adopted,
        })
    }

    /// Merges the pairs the user picked, in order. A pair whose entry was already merged
    /// follows it to where it went; `moved` records where each merged entry went.
    pub async fn apply(
        &self,
        novel_id: i64,
        picks: &[MergePick],
        moved: &mut HashMap<String, String>,
    ) -> Result<MergeApplied, AppError> {
        let mut done = MergeApplied::default();
        for p in picks {
            let (from, into) = (follow(moved, &p.from_uid), follow(moved, &p.into_uid));
            let live = self.repo.entries(novel_id).await?;
            let is_live = |u: &str| live.iter().any(|e| e.uid == u);
            if from == into || !is_live(&from) || !is_live(&into) {
                continue;
            }
            let (_, changed) = self.merge_with_rules(novel_id, &from, &into).await?;
            moved.insert(from, into);
            done.merged += 1;
            done.rules += changed;
        }
        Ok(done)
    }

    /// Merges `from_uid` into `into_uid` as the user asked; the translations and the
    /// names table follow. Returns the kept entry.
    pub async fn merge_by_user(
        &self,
        novel_id: i64,
        from_uid: &str,
        into_uid: &str,
    ) -> Result<WikiEntry, AppError> {
        let (kept, _) = self.merge_with_rules(novel_id, from_uid, into_uid).await?;
        self.names.reindex(novel_id, WIKI_LANG).await?;
        Ok(kept)
    }

    /// Merges `from_uid` into `into_uid` as the user asked and writes the kept name
    /// over the merged one in the translations. Returns the kept entry and the
    /// paragraphs changed.
    async fn merge_with_rules(
        &self,
        novel_id: i64,
        from_uid: &str,
        into_uid: &str,
    ) -> Result<(WikiEntry, usize), AppError> {
        let all = self.repo.entries(novel_id).await?;
        let (Some(from), Some(into)) = (
            all.iter().find(|e| e.uid == from_uid),
            all.iter().find(|e| e.uid == into_uid),
        ) else {
            return Err(invalid("wiki-entry-missing"));
        };
        let rules = rules_for(from, into, &all);
        let kept = self.merge(from_uid, into_uid, true).await?;
        let changed = self.rewriter.rewrite(novel_id, &rules).await?;
        Ok((kept, changed))
    }

    /// Applies what the user kept from smart merge: the pairs, then the AI groups, sharing
    /// where each merged entry went; the names table follows.
    pub async fn apply_kept(
        &self,
        novel_id: i64,
        picks: &[MergePick],
        groups: &[MergeGroupPick],
    ) -> Result<MergeApplied, AppError> {
        let mut moved = HashMap::new();
        let mut done = self.apply(novel_id, picks, &mut moved).await?;
        done.add(&self.apply_groups(novel_id, groups, &mut moved).await?);
        self.names.reindex(novel_id, WIKI_LANG).await?;
        Ok(done)
    }

    /// The AI's groups for one entry: the entry, the candidates found on the device and
    /// the closest names of its kind go in one request. Groups set aside are left out.
    pub async fn ai_for_entry(
        &self,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        uid: &str,
    ) -> Result<Vec<MergeGroup>, AppError> {
        let rec = self.records(novel_id).await?;
        let local = self.for_entry(novel_id, uid).await?;
        let block = merge_groups::entry_block(&rec, uid, &local);
        let skips = self.repo.skips(novel_id).await?;
        Ok(ask_block(llm, &rec, &block, true)
            .await?
            .iter()
            .filter_map(|a| merge_groups::build(&rec, a))
            .filter(|g| !skips.contains(&g.key()))
            .collect())
    }

    /// What the book knows about its entries, for the smart merge AI.
    pub async fn records(&self, novel_id: i64) -> Result<MergeRecords, AppError> {
        load_records(&self.repo, &self.facts, novel_id).await
    }

    /// Writes the wiki into the book's translations: for each entry, the other ways the
    /// chapters wrote it become its Vietnamese name. A spelling two entries claim is left
    /// as it is. Returns the paragraphs and titles changed.
    pub async fn apply_wiki(&self, novel_id: i64) -> Result<usize, AppError> {
        let rec = self.records(novel_id).await?;
        let mut to: HashMap<String, Option<String>> = HashMap::new();
        for e in &rec.all {
            let name = e.shown().trim();
            if name.is_empty() || name == e.name.trim() {
                continue;
            }
            for r in rec.rules(&[], e, name) {
                to.entry(r.find)
                    .and_modify(|t| {
                        if t.as_deref() != Some(r.replace.as_str()) {
                            *t = None;
                        }
                    })
                    .or_insert(Some(r.replace));
            }
        }
        let rules: Vec<Rule> = to
            .into_iter()
            .filter_map(|(find, replace)| replace.map(|replace| Rule { find, replace }))
            .collect();
        self.rewriter.rewrite(novel_id, &rules).await
    }

    /// Applies the AI groups the user kept, after the pairs (`apply`) already merged:
    /// each group's entries go into the kept one (following earlier merges), it takes
    /// the final name and the right original name, and its old names are written over
    /// in the translations.
    pub async fn apply_groups(
        &self,
        novel_id: i64,
        picks: &[MergeGroupPick],
        moved: &mut HashMap<String, String>,
    ) -> Result<MergeApplied, AppError> {
        let mut done = MergeApplied::default();
        for g in picks {
            let (name, raw) = (g.name.trim(), g.raw.trim());
            let rec = self.records(novel_id).await?;
            let mut into_uid = follow(moved, &g.into_uid);
            if name.is_empty() || rec.get(&into_uid).is_none() {
                continue;
            }
            let mut from: Vec<String> = Vec::new();
            for f in &g.from_uids {
                let f = follow(moved, f);
                if f != into_uid && rec.get(&f).is_some() && !from.contains(&f) {
                    from.push(f);
                }
            }
            // The member already named with the right original name is the one kept: a
            // merged entry's row keeps its name, so no other could take it after.
            let named_right =
                |f: &String| !raw.is_empty() && rec.get(f).is_some_and(|e| e.name.trim() == raw);
            if let Some(at) = from.iter().position(named_right) {
                let old = std::mem::replace(&mut into_uid, from.remove(at));
                from.push(old);
            }
            let Some(into) = rec.get(&into_uid) else {
                continue;
            };
            let members: Vec<&WikiEntry> = from.iter().filter_map(|f| rec.get(f)).collect();
            let rules = rec.rules(&members, into, name);
            let mut kept = into.clone();
            for f in &from {
                kept = self.merge(f, &into_uid, true).await?;
                moved.insert(f.clone(), into_uid.clone());
                done.merged += 1;
            }
            let fix = !raw.is_empty()
                && raw != kept.name.trim()
                && self.take_name(novel_id, raw, &into_uid).await?;
            let renamed = kept.shown() != name;
            if renamed || fix {
                let mut names = kept.names.clone();
                names.insert(WIKI_LANG.to_string(), name.to_string());
                let mut aliases = kept.aliases.clone();
                // The wrong name stays as an alias: a chapter that writes it again finds
                // this entry instead of making a new one.
                if fix {
                    aliases.push(kept.name.clone());
                }
                let input = WikiEntryInput {
                    uid: Some(kept.uid.clone()),
                    kind: kept.kind.clone(),
                    name: if fix {
                        raw.to_string()
                    } else {
                        kept.name.clone()
                    },
                    names,
                    aliases,
                    summaries: kept.summaries.clone(),
                    rank: kept.rank,
                    meta: kept.meta.clone(),
                };
                store_user_entry(&self.repo, novel_id, input).await?;
                done.renamed += usize::from(renamed);
                done.fixed += usize::from(fix);
            }
            done.rules += self.rewriter.rewrite(novel_id, &rules).await?;
        }
        Ok(done)
    }

    /// Whether entry `uid` can take original name `raw`: no other live entry has it. A
    /// removed or merged row holding it lets it go, else the fix never happens and the
    /// group is suggested again each time.
    async fn take_name(&self, novel_id: i64, raw: &str, uid: &str) -> Result<bool, AppError> {
        match self.repo.name_holder(novel_id, raw, uid).await? {
            None => Ok(true),
            Some((_, false)) => Ok(false),
            Some((holder, true)) => {
                self.repo.free_name(&holder, now_ms()).await?;
                Ok(true)
            }
        }
    }

    /// Merges the book's entries whose names in `lang` land together in the names table
    /// (closer than `SAME`: the same original, folded), many into one: linked entries
    /// make one set kept as a single entry (the user's, else the one met first). Two
    /// entries of the user's are never merged, nor a pair set aside. Needs the names
    /// given their vectors (`NameIndex::reindex`); returns the merges made.
    pub async fn merge_near(&self, novel_id: i64, lang: &str) -> Result<usize, AppError> {
        let pairs = self.names.close_pairs(novel_id, lang, SAME).await?;
        if pairs.is_empty() {
            return Ok(0);
        }
        let skips = self.repo.skips(novel_id).await?;
        let live: HashMap<String, WikiEntry> = self
            .repo
            .entries(novel_id)
            .await?
            .into_iter()
            .map(|e| (e.uid.clone(), e))
            .collect();
        let mut sets = Sets::default();
        for (a, b, _) in &pairs {
            let (Some(ea), Some(eb)) = (live.get(a), live.get(b)) else {
                continue;
            };
            let user = ea.source == "user" && eb.source == "user";
            if a == b || user || skips.contains(&skip_key([a.as_str(), b.as_str()])) {
                continue;
            }
            sets.link(a, b);
        }
        let mut merges = 0;
        for set in sets.all() {
            let mut set: Vec<&WikiEntry> = set.iter().filter_map(|u| live.get(u)).collect();
            set.sort_by_key(|e| {
                (
                    e.source != "user",
                    e.first_chapter.unwrap_or(i64::MAX),
                    e.uid.clone(),
                )
            });
            let into = set[0];
            for from in &set[1..] {
                if from.source == "user" && into.source == "user" {
                    continue;
                }
                if self.merge(&from.uid, &into.uid, false).await.is_ok() {
                    merges += 1;
                }
            }
        }
        Ok(merges)
    }

    /// Makes entry `from` part of entry `into`: `into` takes `from`'s names as aliases,
    /// the names and descriptions it lacks per language, its relations and notes, and
    /// `from` is removed. A merge the user asked for makes `into` theirs.
    pub async fn merge(
        &self,
        from_uid: &str,
        into_uid: &str,
        by_user: bool,
    ) -> Result<WikiEntry, AppError> {
        if from_uid == into_uid {
            return Err(invalid("wiki-merge-same"));
        }
        let (Some((_, from)), Some((_, into))) = (
            self.repo.entry(from_uid).await?,
            self.repo.entry(into_uid).await?,
        ) else {
            return Err(invalid("wiki-entry-missing"));
        };
        let mut aliases = into.aliases.clone();
        aliases.push(from.name.clone());
        aliases.extend(from.aliases.iter().cloned());
        let aliases = clean_list(aliases, &into.name);
        let mut names = into.names.clone();
        for (lang, name) in &from.names {
            names.entry(lang.clone()).or_insert_with(|| name.clone());
        }
        let mut summaries = into.summaries.clone();
        for (lang, text) in &from.summaries {
            summaries
                .entry(lang.clone())
                .or_insert_with(|| text.clone());
        }
        let fields = EntryFields {
            aliases: kept_aliases(&aliases, &into.name, &names, &into.blocked),
            kind: into.kind.clone(),
            name: into.name.clone(),
            names,
            summaries,
            rank: into.rank.or(from.rank),
            meta: from.meta.clone().merged(into.meta.clone()),
            source: match by_user {
                true => "user".into(),
                false => into.source.clone(),
            },
        };
        let now = now_ms();
        self.repo.update_entry(into_uid, &fields, now).await?;
        let first = match (into.first_chapter, from.first_chapter) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.repo.set_first_chapter(into_uid, first).await?;
        self.repo.move_relations(from_uid, into_uid, now).await?;
        self.repo.move_notes(from_uid, into_uid).await?;
        self.names.move_entry(from_uid, into_uid).await?;
        self.repo
            .remove_entries(&[from_uid.to_string()], now)
            .await?;
        let (_, kept) = self
            .repo
            .entry(into_uid)
            .await?
            .ok_or_else(|| invalid("wiki-entry-missing"))?;
        Ok(kept)
    }
}

/// Where entry `uid` went after the merges in `moved`.
fn follow(moved: &HashMap<String, String>, uid: &str) -> String {
    let mut u = uid.to_string();
    // why: a cycle is impossible by construction; the cap only guards a bad map.
    for _ in 0..64 {
        match moved.get(&u) {
            Some(next) => u = next.clone(),
            None => break,
        }
    }
    u
}

fn invalid(code: &str) -> AppError {
    AppError::Invalid(code.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::{WikiMergeStore, WikiReader};
    use crate::testing::{
        FakeChapterFactsRepo, FakeNameIndex, FakeTranslationRewriter, FakeWikiRepo,
    };
    use std::collections::BTreeMap;

    type Service = WikiMergeService<
        FakeWikiRepo,
        FakeChapterFactsRepo,
        FakeNameIndex,
        FakeTranslationRewriter,
    >;

    fn entry(uid: &str, name: &str, vi: &str, first: Option<i64>) -> WikiEntry {
        WikiEntry {
            uid: uid.into(),
            kind: "character".into(),
            name: name.into(),
            names: BTreeMap::from([("vi".to_string(), vi.to_string())]),
            summaries: BTreeMap::from([("en".to_string(), format!("about {uid}"))]),
            first_chapter: first,
            source: "ai".into(),
            ..Default::default()
        }
    }

    fn service(repo: FakeWikiRepo) -> Service {
        WikiMergeService::new(
            repo,
            FakeChapterFactsRepo::default(),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        )
    }

    fn pair() -> FakeWikiRepo {
        FakeWikiRepo::default()
            .with(entry("a", "Seol-Hwi", "Tuyết Hui", Some(2)))
            .with(entry("b", "Seol Hwi", "Tuyết Huy", Some(5)))
            .with(entry("c", "Mo", "Mặc", None))
    }

    #[tokio::test]
    async fn the_kept_entry_takes_the_others_names_relations_and_chapter() {
        let s = service(
            pair()
                .with_relation("ac", "a", "c", None)
                .with_relation("ab", "a", "b", None)
                .with_note("a", "vi", 2, "young"),
        );
        let kept = s.merge("a", "b", false).await.unwrap();
        assert_eq!(kept.aliases, vec!["Seol-Hwi"]);
        assert_eq!(
            (kept.names["vi"].as_str(), kept.first_chapter),
            ("Tuyết Huy", Some(2))
        );
        assert_eq!(kept.source, "ai");
        let rels = s.repo.relations(1).await.unwrap();
        assert_eq!(rels.len(), 1);
        assert_eq!(
            (rels[0].from_uid.as_str(), rels[0].to_uid.as_str()),
            ("b", "c")
        );
        assert_eq!(s.repo.notes(1).await.unwrap()[0].entry_uid, "b");
        assert_eq!(s.names.moves(), vec![("a".to_string(), "b".to_string())]);
        assert_eq!(s.repo.entries(1).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_merge_by_the_user_rewrites_the_translations_and_is_theirs() {
        let s = service(pair());
        let kept = s.merge_by_user(1, "a", "b").await.unwrap();
        assert_eq!(kept.source, "user");
        let rules = s.rewriter.calls().remove(0).1;
        assert_eq!(rules[0].find, "Tuyết Hui");
        assert_eq!(s.names.calls(), vec![(1, "vi".to_string())]);
    }

    #[tokio::test]
    async fn merging_needs_two_entries() {
        let s = service(pair());
        let same = s.merge("a", "a", true).await.unwrap_err();
        assert_eq!(same.to_string(), "wiki-merge-same");
        let missing = s.merge_by_user(1, "a", "z").await.unwrap_err();
        assert_eq!(missing.to_string(), "wiki-entry-missing");
    }

    #[tokio::test]
    async fn allowing_merges_the_set_and_adopts_loose_names() {
        let s = service(pair());
        let raw = RawName {
            raw: "Seolhwi".into(),
            translated: "Tuyết Hwi".into(),
            ..Default::default()
        };
        let done = s
            .allow(1, "b", &["a".into(), "b".into()], &[raw])
            .await
            .unwrap();
        assert_eq!((done.applied.merged, done.adopted), (1, 1));
        assert_eq!(done.entry.aliases, vec!["Seol-Hwi", "Seolhwi"]);
        assert_eq!(done.entry.source, "user");
        let finds: Vec<String> = s
            .rewriter
            .calls()
            .iter()
            .flat_map(|c| c.1.iter().map(|r| r.find.clone()))
            .collect();
        assert!(finds.contains(&"Tuyết Hwi".to_string()));
    }

    #[tokio::test]
    async fn applied_pairs_follow_entries_already_merged() {
        let s = service(pair());
        let picks = [("a", "c"), ("c", "b"), ("a", "b")].map(|(f, i)| MergePick {
            from_uid: f.into(),
            into_uid: i.into(),
        });
        let done = s.apply(1, &picks, &mut HashMap::new()).await.unwrap();
        assert_eq!(done.merged, 2);
        assert_eq!(s.repo.entries(1).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn for_entry_lists_names_the_chapters_wrote() {
        let facts = FakeChapterFactsRepo::default().with_facts(
            2,
            "vi",
            &[r#"{"entries":[{"name":"Seol Hwi","translated":"Tuyết Huy"}]}"#],
        );
        let s = WikiMergeService::new(
            pair(),
            facts,
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let m = s.for_entry(1, "b").await.unwrap();
        let raw = m.raws.iter().find(|r| r.chapters == vec![2]).unwrap();
        assert_eq!((raw.raw.as_str(), raw.exact), ("Seol Hwi", true));
        assert!(!s.suggest(1).await.unwrap().is_empty());
    }

    fn group(into: &str, from: &[&str], name: &str, raw: &str) -> MergeGroupPick {
        MergeGroupPick {
            into_uid: into.into(),
            from_uids: from.iter().map(|f| f.to_string()).collect(),
            name: name.into(),
            raw: raw.into(),
        }
    }

    #[tokio::test]
    async fn a_group_merges_takes_the_final_name_and_rewrites_old_names() {
        let s = service(pair());
        let done = s
            .apply_groups(
                1,
                &[group("b", &["a"], "Tuyết Huy Mới", "")],
                &mut HashMap::new(),
            )
            .await
            .unwrap();
        assert_eq!((done.merged, done.renamed, done.fixed), (1, 1, 0));
        let (_, kept) = s.repo.entry("b").await.unwrap().unwrap();
        assert_eq!(kept.shown(), "Tuyết Huy Mới");
        assert_eq!(kept.source, "user");
        let finds: Vec<String> = s.rewriter.calls()[0]
            .1
            .iter()
            .map(|r| r.find.clone())
            .collect();
        assert!(finds.contains(&"Tuyết Hui".to_string()), "{finds:?}");
    }

    #[tokio::test]
    async fn the_member_with_the_right_original_name_is_kept() {
        let s = service(
            FakeWikiRepo::default()
                .with(entry("a", "Chích Minh", "Chích Minh", None))
                .with(entry("b", "Cheok Myeong", "Chích Minh", None)),
        );
        let done = s
            .apply_groups(
                1,
                &[group("a", &["b"], "Chích Minh", "Cheok Myeong")],
                &mut HashMap::new(),
            )
            .await
            .unwrap();
        assert_eq!(done.merged, 1);
        let live = s.repo.entries(1).await.unwrap();
        assert_eq!(live.len(), 1);
        assert_eq!(
            (live[0].uid.as_str(), live[0].name.as_str()),
            ("b", "Cheok Myeong")
        );
        assert!(live[0].aliases.contains(&"Chích Minh".to_string()));
    }

    #[tokio::test]
    async fn an_entry_alone_takes_its_right_original_name() {
        let s = service(pair());
        let done = s
            .apply_groups(1, &[group("c", &[], "Mặc", "Muk")], &mut HashMap::new())
            .await
            .unwrap();
        assert_eq!((done.fixed, done.renamed), (1, 0));
        let (_, e) = s.repo.entry("c").await.unwrap().unwrap();
        assert_eq!(
            (e.name.as_str(), e.aliases.clone()),
            ("Muk", vec!["Mo".to_string()])
        );
    }

    #[tokio::test]
    async fn a_removed_rows_name_is_freed_and_a_live_ones_is_not_taken() {
        let s = service(pair());
        s.merge("a", "b", true).await.unwrap();
        let done = s
            .apply_groups(
                1,
                &[group("c", &[], "Mặc", "Seol-Hwi")],
                &mut HashMap::new(),
            )
            .await
            .unwrap();
        assert_eq!(done.fixed, 1);
        let (_, a) = s.repo.entry("a").await.unwrap().unwrap();
        assert_eq!(a.name, "Seol-Hwi #a");
        let done = s
            .apply_groups(
                1,
                &[group("c", &[], "Mặc", "Seol Hwi")],
                &mut HashMap::new(),
            )
            .await
            .unwrap();
        assert_eq!((done.fixed, done.renamed), (0, 0));
    }

    #[tokio::test]
    async fn applying_the_wiki_rewrites_each_entrys_other_spellings() {
        let facts = FakeChapterFactsRepo::default().with_facts(
            2,
            "vi",
            &[r#"{"entries":[{"name":"Seol-Hwi","translated":"Tuyết Hy"},{"name":"Seol Hwi","translated":"Tuyết Hy"}]}"#],
        );
        let s = WikiMergeService::new(
            pair(),
            facts,
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        s.apply_wiki(1).await.unwrap();
        let rules = s.rewriter.calls().remove(0).1;
        let to = |find: &str| {
            rules
                .iter()
                .find(|r| r.find == find)
                .map(|r| r.replace.clone())
        };
        assert_eq!(to("Seol-Hwi"), Some("Tuyết Hui".into()));
        assert_eq!(to("Seol Hwi"), Some("Tuyết Huy".into()));
        // Two entries claim "Tuyết Hy": it is left as it is.
        assert_eq!(to("Tuyết Hy"), None);
    }

    #[tokio::test]
    async fn kept_pairs_and_groups_share_the_moves_and_reindex() {
        let s = service(pair());
        let pick = MergePick {
            from_uid: "a".into(),
            into_uid: "b".into(),
        };
        let done = s
            .apply_kept(1, &[pick], &[group("a", &["c"], "Tuyết Huy", "")])
            .await
            .unwrap();
        assert_eq!(done.merged, 2);
        assert_eq!(s.repo.entries(1).await.unwrap()[0].uid, "b");
        assert_eq!(s.names.calls(), vec![(1, "vi".to_string())]);
    }

    #[tokio::test]
    async fn the_ai_groups_for_an_entry_leave_out_set_aside_ones() {
        let s = service(pair());
        let reply = r#"{"groups":[{"ids":[1,2],"keep":1,"name":"Tuyết Huy Mới","why":"một"}]}"#;
        let llm = Arc::new(crate::testing::FakeChat::new(vec![
            reply.into(),
            reply.into(),
        ]));
        let groups = s.ai_for_entry(llm.clone(), 1, "a").await.unwrap();
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(groups[0].into.uid, "a");
        assert_eq!(groups[0].name, "Tuyết Huy Mới");
        s.repo.add_skip(1, &groups[0].key(), 1).await.unwrap();
        assert!(s.ai_for_entry(llm, 1, "a").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn names_written_two_ways_merge_into_the_one_met_first() {
        let names = FakeNameIndex::default()
            .with_pair("a", "b", 0.01)
            .with_pair("b", "c", 0.2);
        let s = WikiMergeService::new(
            pair(),
            FakeChapterFactsRepo::default(),
            names,
            FakeTranslationRewriter::default(),
        );
        assert_eq!(s.merge_near(1, "vi").await.unwrap(), 1);
        let left: Vec<String> = s
            .repo
            .entries(1)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.uid)
            .collect();
        assert_eq!(left, vec!["a", "c"]);
    }

    #[tokio::test]
    async fn a_pair_set_aside_or_two_of_the_user_s_stay_apart() {
        let mut user = entry("b", "Seol Hwi", "Tuyết Huy", Some(5));
        user.source = "user".into();
        let mut mine = entry("a", "Seol-Hwi", "Tuyết Hui", Some(2));
        mine.source = "user".into();
        let names = || FakeNameIndex::default().with_pair("a", "b", 0.01);
        let s = WikiMergeService::new(
            FakeWikiRepo::default().with(mine).with(user),
            FakeChapterFactsRepo::default(),
            names(),
            FakeTranslationRewriter::default(),
        );
        assert_eq!(s.merge_near(1, "vi").await.unwrap(), 0);
        let s = WikiMergeService::new(
            pair(),
            FakeChapterFactsRepo::default(),
            names(),
            FakeTranslationRewriter::default(),
        );
        s.repo.add_skip(1, &skip_key(["a", "b"]), 1).await.unwrap();
        assert_eq!(s.merge_near(1, "vi").await.unwrap(), 0);
    }
}
