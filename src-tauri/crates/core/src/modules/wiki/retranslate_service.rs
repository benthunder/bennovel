use super::flows::retranslate_flow::ask_name;
use super::load_entry_merge::load_entry_merge;
use super::merge_rules::{rule_ok, safe_find};
use super::retranslate_text::{entry_for, not_new, pair, request, style_examples};
use super::save_user_entry::save_user_entry;
use super::spelling::spelled_in;
use super::store_user_entry::store_user_entry;
use super::{
    ChapterFactsRepo, NameIndex, Passage, PassageRepo, RetranslateKeep, RetranslateKept,
    RetranslateProposal, RetranslateTarget, TranslationRewriter, WikiEntry, WikiEntryInput,
    WikiRepo, WIKI_LANG,
};
use crate::ai_kit::{AiError, Chat};
use crate::modules::replace_rules::Rule;
use crate::shared::{lang_name, AppError};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Passages sent at most.
pub const CONTEXTS: usize = 6;
/// Paragraphs read per name while looking for it.
const SCAN: usize = 40;
/// Other names of the book sent as the translation's style.
const EXAMPLES: usize = 12;

/// Translating one name again: a wiki entry, or words the user selected in the reader.
/// The AI gets the passages where the name stands and proposes a name (`ask`); nothing
/// changes until the user keeps it (`apply`).
pub struct RetranslateService<R, P, F, N, T>
where
    R: WikiRepo,
    P: PassageRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    repo: R,
    passages: P,
    facts: F,
    names: N,
    rewriter: T,
}

impl<R, P, F, N, T> RetranslateService<R, P, F, N, T>
where
    R: WikiRepo,
    P: PassageRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    pub fn new(repo: R, passages: P, facts: F, names: N, rewriter: T) -> Self {
        Self {
            repo,
            passages,
            facts,
            names,
            rewriter,
        }
    }

    /// Asks the LLM for a better translation of `target`; nothing is changed.
    pub async fn ask(
        &self,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        target: &RetranslateTarget,
    ) -> Result<RetranslateProposal, AppError> {
        let all = self.repo.entries(novel_id).await?;
        let (entry, current, found) = self.gather(&all, novel_id, target).await?;
        let book = lang_name(&self.repo.book_lang(novel_id).await?).to_string();
        let kind = entry
            .as_ref()
            .map(|e| e.kind.as_str())
            .unwrap_or("character");
        let skip = entry.as_ref().map(|e| e.uid.as_str());
        let examples = style_examples(&all, kind, skip, EXAMPLES);
        let picked = !target.passage.trim().is_empty()
            && found.first().map(|c| Some(c.chapter - 1))
                == Some(target.chapter_index.map(|i| i as i64));
        let req = request(
            entry.as_ref(),
            &current,
            &found,
            &target.avoid,
            &examples,
            picked,
        );
        let mut a = ask_name(llm.clone(), &book, &req).await?;
        let raw_known = entry
            .as_ref()
            .map(|e| e.name.clone())
            .unwrap_or_else(|| a.raw.clone());
        // The same name back (or the original unchanged): asked once more, firmly.
        if not_new(&a.name, &current, &raw_known, &target.avoid) {
            let again = format!(
                "{req}\n\nYour answer \"{}\" is the current, a rejected or the untranslated name. \
Give a different Vietnamese rendering (Hán-Việt for a Korean, Chinese or Japanese name).",
                a.name.trim()
            );
            let b = ask_name(llm, &book, &again).await?;
            if !b.name.trim().is_empty() {
                a = b;
            }
        }
        let name = a.name.trim().to_string();
        if name.is_empty() {
            return Err(AiError::Other("retranslate-no-answer".into()).into());
        }
        let raw = match &entry {
            // The entry's original stays unless the AI found it is another one.
            Some(e) if a.raw.trim().is_empty() => e.name.clone(),
            _ => a.raw.trim().to_string(),
        };
        Ok(RetranslateProposal {
            uid: entry.as_ref().map(|e| e.uid.clone()),
            raw,
            current,
            name,
            kind: entry
                .as_ref()
                .map(|e| e.kind.clone())
                .unwrap_or_else(|| a.kind.trim().to_string()),
            why: a.why.trim().to_string(),
            contexts: found,
        })
    }

    /// Keeps a translation the user chose: the entry takes the name (a new entry of the
    /// user's when the words had none), the old spellings are written over in the
    /// translated chapters, and smart merge looks at the entry again.
    pub async fn apply(
        &self,
        novel_id: i64,
        keep: RetranslateKeep,
    ) -> Result<RetranslateKept, AppError> {
        let name = keep.name.trim().to_string();
        if name.is_empty() {
            return Err(AiError::Other("wiki-name-empty".into()).into());
        }
        let all = self.repo.entries(novel_id).await?;
        let raw = keep.raw.trim().to_string();
        let has_raw = |e: &WikiEntry| {
            !raw.is_empty() && (e.name.trim() == raw || e.aliases.iter().any(|a| a.trim() == raw))
        };
        let existing = match keep.uid.as_deref() {
            Some(uid) => all.iter().find(|e| e.uid == uid),
            None => all.iter().find(|e| has_raw(e)),
        };
        let (entry, mut changed) = match existing {
            Some(e) => {
                let mut names = e.names.clone();
                names.insert(WIKI_LANG.to_string(), name.clone());
                let mut aliases = e.aliases.clone();
                // The original the AI found, when the entry did not have it.
                let taken = all.iter().any(|o| o.uid != e.uid && has_raw(o));
                if !raw.is_empty() && raw != e.name.trim() && !aliases.contains(&raw) && !taken {
                    aliases.push(raw.clone());
                }
                let input = WikiEntryInput {
                    uid: Some(e.uid.clone()),
                    kind: e.kind.clone(),
                    name: e.name.clone(),
                    names,
                    aliases,
                    summaries: e.summaries.clone(),
                    rank: e.rank,
                    meta: e.meta.clone(),
                };
                save_user_entry(&self.repo, &self.names, &self.rewriter, novel_id, input).await?
            }
            None => {
                let kind = match keep.kind.trim() {
                    "" => "term".to_string(),
                    k => k.to_string(),
                };
                let input = WikiEntryInput {
                    uid: None,
                    kind,
                    name: if raw.is_empty() {
                        name.clone()
                    } else {
                        raw.clone()
                    },
                    names: BTreeMap::from([(WIKI_LANG.to_string(), name.clone())]),
                    aliases: vec![],
                    summaries: BTreeMap::new(),
                    rank: None,
                    meta: Default::default(),
                };
                (store_user_entry(&self.repo, novel_id, input).await?, 0)
            }
        };
        // The words selected, when they were another spelling of the name.
        let others = self.repo.entries(novel_id).await?;
        let rules: Vec<Rule> = keep
            .old
            .iter()
            .map(|o| o.trim().to_string())
            .filter(|o| {
                !o.is_empty()
                    && *o != raw
                    && safe_find(o, &name)
                    && rule_ok(o, &name)
                    && !others.iter().any(|x| x.uid != entry.uid && x.shown() == o)
            })
            .map(|find| Rule {
                find,
                replace: name.clone(),
            })
            .collect();
        if !rules.is_empty() {
            changed += self.rewriter.rewrite(novel_id, &rules).await?;
        }
        self.names.reindex(novel_id, WIKI_LANG).await?;
        let merge = load_entry_merge(&self.repo, &self.facts, novel_id, &entry.uid).await?;
        Ok(RetranslateKept {
            entry,
            changed,
            merge,
        })
    }

    /// What to send for `target`: the entry (if any), the name as translated now and
    /// the passages, the one the user selected the words in first.
    async fn gather(
        &self,
        all: &[WikiEntry],
        novel_id: i64,
        target: &RetranslateTarget,
    ) -> Result<(Option<WikiEntry>, String, Vec<Passage>), AppError> {
        let entry = match target.uid.as_deref() {
            Some(uid) => Some(
                all.iter()
                    .find(|e| e.uid == uid)
                    .cloned()
                    .ok_or_else(|| AiError::Other("wiki-entry-missing".into()))?,
            ),
            None => entry_for(all, &target.text),
        };
        let first = match target.chapter_index {
            Some(i) => self.passages.chapter_at(novel_id, i).await?,
            None => None,
        };
        let text = target.text.trim().to_string();
        let (current, mut found) = match &entry {
            Some(e) => (
                e.shown().to_string(),
                self.entry_contexts(novel_id, e, first, CONTEXTS).await?,
            ),
            None => {
                if text.is_empty() {
                    return Err(AiError::Other("retranslate-empty".into()).into());
                }
                // The words may be the translation's or the original's.
                let words = std::slice::from_ref(&text);
                let mut found = self
                    .contexts(novel_id, words, false, first, CONTEXTS)
                    .await?;
                if found.is_empty() {
                    found = self
                        .contexts(novel_id, words, true, first, CONTEXTS)
                        .await?;
                }
                (text.clone(), found)
            }
        };
        let passage = target.passage.trim();
        if let (false, Some(i)) = (passage.is_empty(), target.chapter_index) {
            let words = [if text.is_empty() {
                current.clone()
            } else {
                text
            }];
            let mut near = self.contexts(novel_id, &words, false, first, SCAN).await?;
            near.extend(self.contexts(novel_id, &words, true, first, SCAN).await?);
            let best = near
                .into_iter()
                .filter(|c| c.chapter == i as i64 + 1)
                .map(|c| (overlap(&c, passage), c))
                .filter(|(n, _)| *n > 0)
                .max_by_key(|(n, _)| *n)
                .map(|(_, c)| c);
            if let Some(best) = best {
                found.retain(|c| c != &best);
                found.insert(0, best);
            }
        }
        found.truncate(CONTEXTS);
        Ok((entry, current, found))
    }

    /// Where entry `uid` stands in the book (the original beside its translation), so
    /// the user can check a smart merge suggestion; `max` passages at most.
    pub async fn entry_passages(
        &self,
        novel_id: i64,
        uid: &str,
        max: usize,
    ) -> Result<Vec<Passage>, AppError> {
        let Some((_, e)) = self.repo.entry(uid).await? else {
            return Ok(vec![]);
        };
        self.entry_contexts(novel_id, &e, None, max).await
    }

    /// Where an entry stands: by its original names, else by its Vietnamese one.
    async fn entry_contexts(
        &self,
        novel_id: i64,
        e: &WikiEntry,
        first: Option<i64>,
        max: usize,
    ) -> Result<Vec<Passage>, AppError> {
        let raws: Vec<String> = std::iter::once(e.name.clone())
            .chain(e.aliases.iter().cloned())
            .collect();
        let found = self.contexts(novel_id, &raws, true, first, max).await?;
        if !found.is_empty() {
            return Ok(found);
        }
        let shown = [e.shown().to_string()];
        self.contexts(novel_id, &shown, false, first, max).await
    }

    /// Where `names` stand in the book: in the original (`raw`) or the translation,
    /// chapter `first` (an id) before the others; at most `max` passages, one per paragraph.
    async fn contexts(
        &self,
        novel_id: i64,
        names: &[String],
        raw: bool,
        first: Option<i64>,
        max: usize,
    ) -> Result<Vec<Passage>, AppError> {
        let mut out: Vec<Passage> = Vec::new();
        let mut seen: Vec<(i64, i64)> = Vec::new();
        for name in names {
            let name = name.trim();
            if name.chars().count() < 2 {
                continue;
            }
            let found = self
                .passages
                .paragraphs_with(novel_id, name, raw, first, SCAN)
                .await?;
            for p in found {
                if out.len() >= max {
                    return Ok(out);
                }
                if seen.contains(&(p.chapter_id, p.position)) {
                    continue;
                }
                let Some(at) = p
                    .sentences
                    .iter()
                    .position(|s| s.contains(name) || spelled_in(s, name))
                else {
                    continue;
                };
                seen.push((p.chapter_id, p.position));
                let other = self
                    .passages
                    .sentences_at(p.chapter_id, p.position, !raw)
                    .await?;
                let (mine, theirs) = pair(&p.sentences, at, &other);
                let (raw_text, translated) = if raw { (mine, theirs) } else { (theirs, mine) };
                out.push(Passage {
                    chapter: p.number,
                    raw: raw_text,
                    translated,
                });
            }
        }
        Ok(out)
    }
}

/// How much of a passage is in the paragraph the user selected (letters of the
/// sentences both have).
fn overlap(c: &Passage, selected: &str) -> usize {
    c.translated
        .split_inclusive(['.', '!', '?', '…'])
        .chain(c.raw.split_inclusive(['.', '!', '?', '…']))
        .map(str::trim)
        .filter(|s| s.chars().count() > 3 && selected.contains(s))
        .map(|s| s.chars().count())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        wiki_entry, FakeChapterFactsRepo, FakeChat, FakeNameIndex, FakePassageRepo,
        FakeTranslationRewriter, FakeWikiRepo,
    };
    use serde_json::json;

    type Service = RetranslateService<
        FakeWikiRepo,
        FakePassageRepo,
        FakeChapterFactsRepo,
        FakeNameIndex,
        FakeTranslationRewriter,
    >;

    fn text() -> FakePassageRepo {
        FakePassageRepo::default().with(
            1,
            5,
            &[
                "The night was cold.",
                "Seol-Hwi drew his sword.",
                "Nobody moved.",
            ],
            &["Đêm lạnh.", "Tuyết Hui rút kiếm.", "Không ai động đậy."],
        )
    }

    fn service(repo: FakeWikiRepo, passages: FakePassageRepo) -> Service {
        RetranslateService::new(
            repo,
            passages,
            FakeChapterFactsRepo::default(),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        )
    }

    fn chat(replies: &[&str]) -> Arc<FakeChat> {
        Arc::new(FakeChat::new(replies.iter().map(|r| json!(r)).collect()))
    }

    fn sent(llm: &FakeChat, i: usize) -> String {
        llm.calls()[i].to_string()
    }

    #[tokio::test]
    async fn an_entry_is_sent_with_the_sentences_around_it_and_the_kept_name_is_merged() {
        let s = service(
            FakeWikiRepo::default()
                .with(wiki_entry("a", "character", "Seol-Hwi", "Tuyết Hui"))
                .with(wiki_entry("b", "character", "Seol Hwi", "Tuyết Huy")),
            text(),
        );
        let llm = chat(&[
            r#"{"raw":"Seol-Hwi","name":"Tuyết Huy","kind":"character","why":"Phiên âm chuẩn."}"#,
        ]);
        let target = RetranslateTarget {
            uid: Some("a".into()),
            ..Default::default()
        };
        let p = s.ask(llm.clone(), 1, &target).await.unwrap();
        assert_eq!(
            (p.current.as_str(), p.name.as_str()),
            ("Tuyết Hui", "Tuyết Huy")
        );
        assert_eq!(p.contexts.len(), 1);
        assert_eq!(
            p.contexts[0].raw,
            "The night was cold. Seol-Hwi drew his sword. Nobody moved."
        );
        assert_eq!(
            p.contexts[0].translated,
            "Đêm lạnh. Tuyết Hui rút kiếm. Không ai động đậy."
        );
        assert!(sent(&llm, 0).contains("Original: The night was cold."));
        let keep = RetranslateKeep {
            uid: Some("a".into()),
            raw: p.raw,
            name: p.name,
            ..Default::default()
        };
        let kept = s.apply(1, keep).await.unwrap();
        assert_eq!(kept.entry.shown(), "Tuyết Huy");
        assert_eq!(kept.changed, 1);
        assert_eq!(s.rewriter.calls()[0].1[0].find, "Tuyết Hui");
        // Back to step 1: the new name is another entry's, so they are offered as one.
        assert_eq!(kept.merge.pairs.len(), 1);
    }

    #[tokio::test]
    async fn an_entrys_passages_pair_the_original_with_its_translation() {
        let s = service(
            FakeWikiRepo::default().with(wiki_entry("a", "character", "Seol-Hwi", "Tuyết Hui")),
            text(),
        );
        let found = s.entry_passages(1, "a", 3).await.unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].raw.contains("Seol-Hwi drew his sword."));
        assert!(found[0].translated.contains("Tuyết Hui rút kiếm."));
        assert!(s.entry_passages(1, "gone", 3).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn asking_again_never_gives_back_the_current_or_a_rejected_name() {
        let s = service(
            FakeWikiRepo::default()
                .with(wiki_entry("a", "character", "Ah Ryeong", "Ah Ryeong"))
                .with(wiki_entry("b", "character", "Hye Un", "Huệ Vân")),
            text(),
        );
        let llm = chat(&[
            r#"{"raw":"Ah Ryeong","name":"Ah Ryeong","kind":"character","why":"Giữ nguyên."}"#,
            r#"{"raw":"Ah Ryeong","name":"A Linh","kind":"character","why":"Hán-Việt."}"#,
        ]);
        let target = RetranslateTarget {
            uid: Some("a".into()),
            avoid: vec!["A Lăng".into()],
            ..Default::default()
        };
        let p = s.ask(llm.clone(), 1, &target).await.unwrap();
        assert_eq!(p.name, "A Linh");
        assert_eq!(llm.calls().len(), 2);
        assert!(sent(&llm, 0).contains("Rejected already (give another): A Lăng"));
        // The translation's style for other names goes along.
        assert!(sent(&llm, 0).contains("Hye Un → Huệ Vân"));
        assert!(sent(&llm, 1).contains("Give a different Vietnamese rendering"));
    }

    #[tokio::test]
    async fn a_source_written_another_way_is_still_found() {
        let passages = FakePassageRepo::default()
            .with(1, 7, &["Then Baek-ho drew his sword."], &[])
            .with(1, 8, &["Baekhong waited outside."], &[]);
        let s = service(FakeWikiRepo::default(), passages);
        let found = s
            .contexts(1, &["Baek Ho".to_string()], true, None, 5)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].raw, "Then Baek-ho drew his sword.");
    }

    #[tokio::test]
    async fn the_paragraph_the_words_were_selected_in_goes_first() {
        let passages = text().with(
            1,
            9,
            &["Later, Seol-Hwi smiled at the sect leader."],
            &["Về sau, Tuyết Hui mỉm cười với tông chủ."],
        );
        let s = service(FakeWikiRepo::default(), passages);
        let llm = chat(&[r#"{"raw":"Seol-Hwi","name":"Tuyết Huy","kind":"character","why":""}"#]);
        let target = RetranslateTarget {
            text: "Tuyết Hui".into(),
            chapter_index: Some(0),
            passage: "Về sau, Tuyết Hui mỉm cười với tông chủ.".into(),
            ..Default::default()
        };
        let p = s.ask(llm.clone(), 1, &target).await.unwrap();
        assert_eq!(
            p.contexts[0].raw,
            "Later, Seol-Hwi smiled at the sect leader."
        );
        assert_eq!(p.contexts.len(), 2);
        assert!(sent(&llm, 0).contains("the passage the user selected"));
    }

    #[tokio::test]
    async fn selected_words_without_an_entry_become_one() {
        let s = service(FakeWikiRepo::default(), text());
        let llm = chat(&[r#"{"raw":"Seol-Hwi","name":"Tuyết Huy","kind":"character","why":""}"#]);
        let target = RetranslateTarget {
            text: "Tuyết Hui".into(),
            chapter_index: Some(0),
            ..Default::default()
        };
        let p = s.ask(llm, 1, &target).await.unwrap();
        assert_eq!(p.uid, None);
        assert_eq!(p.contexts.len(), 1);
        assert!(p.contexts[0].raw.contains("Seol-Hwi drew his sword."));
        let keep = RetranslateKeep {
            uid: None,
            raw: p.raw,
            name: p.name,
            kind: p.kind,
            old: vec!["Tuyết Hui".into()],
        };
        let kept = s.apply(1, keep).await.unwrap();
        assert_eq!(
            (kept.entry.name.as_str(), kept.entry.kind.as_str()),
            ("Seol-Hwi", "character")
        );
        assert_eq!(kept.changed, 1);
        let rules = &s.rewriter.calls()[0].1;
        assert_eq!(
            (rules[0].find.as_str(), rules[0].replace.as_str()),
            ("Tuyết Hui", "Tuyết Huy")
        );
    }

    #[tokio::test]
    async fn an_empty_answer_or_name_is_refused() {
        let s = service(FakeWikiRepo::default(), text());
        let target = RetranslateTarget {
            text: "Tuyết Hui".into(),
            ..Default::default()
        };
        let err = s.ask(chat(&["?", "?"]), 1, &target).await.unwrap_err();
        assert!(err.to_string().contains("retranslate-no-answer"));
        let err = s.apply(1, RetranslateKeep::default()).await.unwrap_err();
        assert!(err.to_string().contains("wiki-name-empty"));
        let empty = RetranslateTarget::default();
        assert!(s.ask(chat(&[]), 1, &empty).await.is_err());
    }
}
