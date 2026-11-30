use super::merge_rules::{rule_ok, rules_for, safe_find};
use super::merge_sets;
use super::name_rules::{clean_list, kept_aliases};
use super::store_user_entry::store_user_entry;
use super::{
    found_names, AllowedMerge, ChapterFactsRepo, EntryFields, EntryMerge, MergeApplied, MergePick,
    MergeSuggestion, NameIndex, RawName, TranslationRewriter, WikiEntry, WikiEntryInput, WikiRepo,
    WIKI_LANG,
};
use crate::modules::replace_rules::Rule;
use crate::shared::{now_ms, AppError};
use std::collections::HashMap;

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

    /// The book's live entries that look like one, for the user to review.
    pub async fn suggest(&self, novel_id: i64) -> Result<Vec<MergeSuggestion>, AppError> {
        let all = self.repo.entries(novel_id).await?;
        let skips = self.repo.skips(novel_id).await?;
        Ok(merge_sets::suggest(&all, &skips))
    }

    /// Smart merge for one entry: the original names translated as its name, and the
    /// entries that look like it.
    pub async fn for_entry(&self, novel_id: i64, uid: &str) -> Result<EntryMerge, AppError> {
        let all = self.repo.entries(novel_id).await?;
        let skips = self.repo.skips(novel_id).await?;
        let found = found_names(&self.facts.facts_in(novel_id, WIKI_LANG).await?);
        Ok(merge_sets::for_entry(&all, &skips, &found, uid))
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
}
