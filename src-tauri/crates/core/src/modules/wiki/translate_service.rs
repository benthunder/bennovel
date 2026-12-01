use super::flows::wiki_translate_flow::ask_batch;
use super::missing_words::missing_words;
use super::translate_batches::{jobs, Item};
use super::{TranslateSection, WikiRepo, WikiTranslated, RAW, WIKI_LANG};
use crate::ai_kit::{AiError, Chat};
use crate::shared::{lang_name, now_ms, AppError};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

/// Requests running at once.
const PARALLEL: usize = 4;

/// Translating a book's wiki with the user's LLM: names, descriptions and relation words.
pub struct WikiTranslateService<R: WikiRepo> {
    repo: R,
}

impl<R: WikiRepo> WikiTranslateService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// Fills in what `lang` is missing, then keeps only the Vietnamese words where they
    /// are there. Returns how many entries and relations were translated.
    pub async fn translate(
        &self,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        lang: &str,
    ) -> Result<usize, AppError> {
        let done = self.translate_missing(llm, novel_id, lang).await?;
        self.only_vi(novel_id).await?;
        Ok(done)
    }

    /// Fills in what `lang` is missing (`missing_words`). Each section (a kind of entry,
    /// the relations) goes in batches, `PARALLEL` requests at a time. Only adds: words
    /// already in `lang` stay. A failed batch is an error only when nothing at all could
    /// be filled in; what is still missing goes in on the next try.
    pub async fn translate_missing(
        &self,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        lang: &str,
    ) -> Result<usize, AppError> {
        let book = self.repo.book_lang(novel_id).await?;
        let target = if lang == RAW { book.as_str() } else { lang };
        let raw = lang == RAW || lang == book;
        let (entries, relations) = missing_words(
            self.repo.entries(novel_id).await?,
            self.repo.relations(novel_id).await?,
            lang,
            raw,
        );
        let jobs = jobs(&entries, &relations, lang, raw);
        let (answers, failed) = ask_all(llm, lang_name(target), &jobs);
        let now = now_ms();
        let mut changed = 0;
        for answer in answers {
            for t in answer.entries {
                let Some(e) = entries.get(t.id) else { continue };
                let mut names = e.names.clone();
                let mut summaries = e.summaries.clone();
                if !raw && !t.name.trim().is_empty() {
                    names
                        .entry(lang.to_string())
                        .or_insert_with(|| t.name.trim().to_string());
                }
                if !e.summaries.is_empty() && !t.summary.trim().is_empty() {
                    summaries
                        .entry(lang.to_string())
                        .or_insert_with(|| t.summary.trim().to_string());
                }
                if names != e.names || summaries != e.summaries {
                    self.repo
                        .set_entry_words(&e.uid, &names, &summaries, Some(now))
                        .await?;
                    changed += 1;
                }
            }
            for t in answer.relations {
                let (Some(r), label) = (relations.get(t.id), t.label.trim()) else {
                    continue;
                };
                if label.is_empty() {
                    continue;
                }
                let mut labels = r.labels.clone();
                labels.insert(lang.to_string(), label.to_string());
                self.repo
                    .set_relation_labels(&r.uid, &labels, Some(now))
                    .await?;
                changed += 1;
            }
        }
        match failed {
            Some(e) if changed == 0 => Err(e.into()),
            _ => Ok(changed),
        }
    }

    /// Drops every language but Vietnamese from a book's live wiki where the Vietnamese
    /// words are there; returns how many entries and relations changed.
    pub async fn only_vi(&self, novel_id: i64) -> Result<usize, AppError> {
        let mut n = 0;
        for e in self.repo.entries(novel_id).await? {
            let (names, summaries) = (vi_only(&e.names), vi_only(&e.summaries));
            if names.is_some() || summaries.is_some() {
                let names = names.unwrap_or(e.names);
                let summaries = summaries.unwrap_or(e.summaries);
                // why: as the one-off migration did, this is not a change that syncs.
                self.repo
                    .set_entry_words(&e.uid, &names, &summaries, None)
                    .await?;
                n += 1;
            }
        }
        for r in self.repo.relations(novel_id).await? {
            if let Some(labels) = vi_only(&r.labels) {
                self.repo.set_relation_labels(&r.uid, &labels, None).await?;
                n += 1;
            }
        }
        Ok(n)
    }
}

/// Only the Vietnamese words, when they are there beside others.
fn vi_only(words: &BTreeMap<String, String>) -> Option<BTreeMap<String, String>> {
    let vi = words.get(WIKI_LANG)?;
    (words.len() > 1).then(|| BTreeMap::from([(WIKI_LANG.to_string(), vi.clone())]))
}

/// Runs the batches on `PARALLEL` threads; an LLM that can't be used stops the rest.
/// Returns the answers and the first failure.
fn ask_all(
    llm: Arc<dyn Chat>,
    lang: &str,
    jobs: &[(TranslateSection, Vec<Item>)],
) -> (Vec<WikiTranslated>, Option<AiError>) {
    let answers: Mutex<Vec<WikiTranslated>> = Mutex::default();
    let failed: Mutex<Option<AiError>> = Mutex::default();
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    // why: `Chat` blocks, so requests run together only on threads of their own.
    std::thread::scope(|s| {
        for _ in 0..PARALLEL.min(jobs.len()) {
            s.spawn(|| {
                while !stop.load(SeqCst) {
                    let Some((section, items)) = jobs.get(next.fetch_add(1, SeqCst)) else {
                        return;
                    };
                    let (answer, error) =
                        futures::executor::block_on(ask_batch(llm.clone(), lang, *section, items));
                    answers.lock().unwrap().push(answer);
                    if let Some(e) = error {
                        if matches!(e, AiError::Auth(_) | AiError::NotSet | AiError::Network(_)) {
                            stop.store(true, SeqCst);
                        }
                        failed.lock().unwrap().get_or_insert(e);
                    }
                }
            });
        }
    });
    (answers.into_inner().unwrap(), failed.into_inner().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::{NewRelation, WikiEntry};
    use crate::modules::wiki::{WikiReader, WikiRelationStore};
    use crate::testing::{wiki_entry, FakeWikiRepo, FnChat};
    use serde_json::{json, Value};

    fn entry(uid: &str, kind: &str, raw: &str) -> WikiEntry {
        let mut e = wiki_entry(uid, kind, raw, "");
        e.names.clear();
        e
    }

    async fn relate(repo: &FakeWikiRepo, kind: &str) {
        let rel = NewRelation {
            novel_id: 1,
            from_uid: "lin".into(),
            to_uid: "city".into(),
            kind: kind.into(),
            labels: BTreeMap::new(),
            note: String::new(),
            first_chapter: None,
        };
        repo.insert_relation(&rel, 1).await.unwrap();
    }

    #[tokio::test]
    async fn translates_what_a_language_is_missing() {
        let mut lin = wiki_entry("lin", "character", "林动", "Lâm Động");
        lin.summaries.insert("vi".into(), "Nhân vật chính.".into());
        let repo = FakeWikiRepo::default()
            .in_lang("zh")
            .with(lin)
            .with(entry("city", "place", "炎城"));
        relate(&repo, "nghĩa phụ").await;
        relate(&repo, "located_in").await;
        let s = WikiTranslateService::new(repo);
        let llm = Arc::new(FnChat::new(|system, user| {
            assert!(system.contains("English"));
            Ok(if user.contains("\"relations\"") {
                r#"{"relations":[{"id":0,"label":"godfather"}]}"#.into()
            } else if user.contains("林动") {
                r#"{"entries":[{"id":"0","name":"Lin Dong","summary":"The hero."}]}"#.into()
            } else {
                r#"{"entries":[{"id":0,"name":"Yan City"}]}"#.into()
            })
        }));
        assert_eq!(s.translate_missing(llm.clone(), 1, "en").await.unwrap(), 3);
        let all = s.repo.entries(1).await.unwrap();
        let lin = all.iter().find(|e| e.uid == "lin").unwrap();
        assert_eq!(
            (lin.names["en"].as_str(), lin.names["vi"].as_str()),
            ("Lin Dong", "Lâm Động")
        );
        assert_eq!(lin.summaries["en"], "The hero.");
        let city = all.iter().find(|e| e.uid == "city").unwrap();
        assert_eq!(city.names["en"], "Yan City");
        // No description anywhere, so none is asked for.
        assert!(city.summaries.is_empty());
        let rels = s.repo.relations(1).await.unwrap();
        let free = rels.iter().find(|r| r.kind == "nghĩa phụ").unwrap();
        assert_eq!(free.labels["en"], "godfather");
        // Nothing is missing now; the typed relation never needed words.
        assert_eq!(s.translate_missing(llm.clone(), 1, "en").await.unwrap(), 0);
        // One request per section: the characters, the places, the relations.
        assert_eq!(llm.calls().len(), 3);
        // A reply that is no JSON fills nothing in, and says so.
        let chatty = Arc::new(FnChat::new(|_, _| Ok("Sure! Here are the names.".into())));
        let err = s.translate_missing(chatty, 1, "ko").await.unwrap_err();
        assert!(matches!(err, AppError::Ai(AiError::Other(_))));
    }

    #[tokio::test]
    async fn translates_a_big_wiki_in_small_batches_a_few_at_once() {
        let mut repo = FakeWikiRepo::default().in_lang("zh");
        let long = "长".repeat(900);
        for kind in ["character", "place", "skill"] {
            for n in 0..20 {
                let mut e = entry(&format!("{kind}{n}"), kind, &format!("{kind}-{n}"));
                e.summaries.insert(RAW.into(), long.clone());
                repo = repo.with(e);
            }
        }
        let s = WikiTranslateService::new(repo);
        let llm = Arc::new(
            FnChat::new(|_, user| {
                let v: Value = serde_json::from_str(user).unwrap();
                let list = v["entries"].as_array().unwrap();
                if list.len() > 6 {
                    return Ok(r#"{"entries":[{"id":0,"name":"cut"#.into());
                }
                let out: Vec<Value> = list
                    .iter()
                    .map(|e| json!({ "id": e["id"], "name": format!("EN {}", e["original_name"].as_str().unwrap()), "summary": "Done." }))
                    .collect();
                Ok(json!({ "entries": out }).to_string())
            })
            .slow(20),
        );
        assert_eq!(s.translate_missing(llm.clone(), 1, "en").await.unwrap(), 60);
        let sizes: Vec<usize> = llm
            .calls()
            .iter()
            .map(|u| {
                serde_json::from_str::<Value>(u).unwrap()["entries"]
                    .as_array()
                    .unwrap()
                    .len()
            })
            .collect();
        // About 5,000 characters a request: 5 long entries, never one big request.
        assert!(sizes.iter().all(|n| *n <= 6), "{sizes:?}");
        assert_eq!(sizes.iter().sum::<usize>(), 60);
        assert!(llm.most_at_once() > 1 && llm.most_at_once() <= PARALLEL);
        let all = s.repo.entries(1).await.unwrap();
        assert!(all
            .iter()
            .all(|e| e.names["en"] == format!("EN {}", e.name)));
    }

    #[tokio::test]
    async fn the_wiki_keeps_only_its_vietnamese_words() {
        let mut lin = wiki_entry("lin", "character", "林动", "Lâm Động");
        lin.names.insert("en".into(), "Lin Dong".into());
        let mut qing = entry("qing", "character", "青檀");
        qing.names.insert("en".into(), "Qing Tan".into());
        let s = WikiTranslateService::new(FakeWikiRepo::default().with(lin).with(qing));
        assert_eq!(s.only_vi(1).await.unwrap(), 1);
        let all = s.repo.entries(1).await.unwrap();
        let lin = all.iter().find(|e| e.uid == "lin").unwrap();
        assert_eq!(lin.names.keys().collect::<Vec<_>>(), vec!["vi"]);
        // Not in Vietnamese yet: kept until it is translated.
        let qing = all.iter().find(|e| e.uid == "qing").unwrap();
        assert_eq!(qing.names["en"], "Qing Tan");
    }
}
