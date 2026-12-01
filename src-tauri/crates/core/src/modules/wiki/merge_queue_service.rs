//! The AI step of smart merge for the whole wiki as a queue: starting cuts the wiki in
//! blocks (`merge_groups::wiki_blocks`), a worker asks the LLM about them one by one
//! (`work_next`; the app runs a few workers at a time) and keeps each answer, so a run
//! cut short carries on and the user can review the groups found so far (`status`).
//!
//! A lost connection, a busy server or a rate limit is tried again after `waits`; when
//! it still fails, the book's blocks left wait as paused with the error. A block whose
//! answer can't be used fails alone and can be tried again.

use super::flows::merge_flow::ask_block;
use super::load_records::load_records;
use super::{merge_groups, merge_sets};
use super::{
    ChapterFactsRepo, MergeAnswer, MergeBlock, MergeQueueRepo, MergeRecords, MergeRun, WikiEntry,
    WikiRepo,
};
use crate::ai_kit::Chat;
use crate::shared::{now_ms, AppError};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// Waits before each next try of a block when the LLM can't be reached.
const WAITS: [Duration; 2] = [Duration::from_secs(15), Duration::from_secs(45)];

pub struct WikiMergeQueueService<R, F, Q>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    Q: MergeQueueRepo,
{
    repo: R,
    facts: F,
    queue: Q,
    waits: Vec<Duration>,
}

impl<R, F, Q> WikiMergeQueueService<R, F, Q>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    Q: MergeQueueRepo,
{
    pub fn new(repo: R, facts: F, queue: Q) -> Self {
        Self {
            repo,
            facts,
            queue,
            waits: WAITS.to_vec(),
        }
    }

    /// Other waits between tries (tests use none).
    pub fn with_waits(mut self, waits: Vec<Duration>) -> Self {
        self.waits = waits;
        self
    }

    /// Starts a book's run: the wiki cut in blocks, all queued. A run with blocks left
    /// carries on instead (its paused and failed blocks queued again), unless `fresh`.
    pub async fn start(&self, novel_id: i64, fresh: bool) -> Result<MergeRun, AppError> {
        if fresh || self.queue.left(novel_id).await? == 0 {
            let rec = load_records(&self.repo, &self.facts, novel_id).await?;
            let skips = self.repo.skips(novel_id).await?;
            let pairs = merge_sets::suggest(&rec.all, &skips);
            let blocks = merge_groups::wiki_blocks(&rec, &pairs);
            self.queue.replace(novel_id, &blocks, now_ms()).await?;
        } else {
            self.queue.requeue(novel_id, &["paused", "failed"]).await?;
        }
        self.queue.counts(novel_id).await
    }

    /// After a chapter: the groups of entries the device finds alike that no block of
    /// the book's run has asked about yet are queued for the LLM, so it decides on new
    /// name clashes without a whole-wiki run. Only for a book whose wiki learns; returns
    /// the blocks added.
    pub async fn queue_new(&self, novel_id: i64) -> Result<usize, AppError> {
        if !self.repo.state(novel_id).await?.0 {
            return Ok(0);
        }
        let rec = load_records(&self.repo, &self.facts, novel_id).await?;
        let skips = self.repo.skips(novel_id).await?;
        let pairs = merge_sets::suggest(&rec.all, &skips);
        let asked: Vec<HashSet<String>> = self
            .queue
            .blocks(novel_id)
            .await?
            .into_iter()
            .map(|b| b.into_iter().collect())
            .collect();
        let new: Vec<Vec<usize>> = merge_groups::units(&rec, &pairs)
            .into_iter()
            .filter(|u| u.len() > 1)
            .filter(|u| {
                !asked
                    .iter()
                    .any(|b| u.iter().all(|&i| b.contains(&rec.all[i].uid)))
            })
            .collect();
        let blocks = merge_groups::uid_blocks(&rec, &new);
        if !blocks.is_empty() {
            self.queue.add(novel_id, &blocks, now_ms()).await?;
        }
        Ok(blocks.len())
    }

    /// What the user can do with a book's run: pause, resume, retry or clear.
    pub async fn control(&self, novel_id: i64, action: &str) -> Result<MergeRun, AppError> {
        match action {
            "pause" => self.queue.pause(novel_id).await?,
            "resume" => self.queue.requeue(novel_id, &["paused"]).await?,
            "retry" => self.queue.requeue(novel_id, &["failed"]).await?,
            "clear" => self.queue.clear(novel_id).await?,
            _ => 0,
        };
        self.queue.counts(novel_id).await
    }

    /// Blocks cut short when the app closed go back in the queue.
    pub async fn recover(&self) -> Result<usize, AppError> {
        self.queue.recover().await
    }

    pub async fn counts(&self, novel_id: i64) -> Result<MergeRun, AppError> {
        self.queue.counts(novel_id).await
    }

    /// No LLM to ask: every queued block waits with `error`. Returns the books' counts.
    pub async fn hold_all(&self, error: &str) -> Result<Vec<MergeRun>, AppError> {
        let mut out = Vec::new();
        for novel_id in self.queue.hold_all(error).await? {
            out.push(self.queue.counts(novel_id).await?);
        }
        Ok(out)
    }

    /// A book's run with the groups its blocks found, against the wiki now: a group
    /// already merged, renamed or set aside is gone from the list.
    pub async fn status(&self, novel_id: i64) -> Result<MergeRun, AppError> {
        let mut run = self.queue.counts(novel_id).await?;
        if run.done == 0 {
            return Ok(run);
        }
        let rec = load_records(&self.repo, &self.facts, novel_id).await?;
        let mut seen: HashSet<String> = self.repo.skips(novel_id).await?;
        for (_, answers) in self.queue.answers(novel_id).await? {
            for g in answers.iter().filter_map(|a| merge_groups::build(&rec, a)) {
                if seen.insert(g.key()) {
                    run.groups.push(g);
                }
            }
        }
        Ok(run)
    }

    /// Takes the groups the user just merged out of the run's answers: one whose entries
    /// are all in a merged set (or gone since) would be built again against the wiki,
    /// where its name may still differ from what the user kept, and come back after
    /// each merge. `sets` are each merge's entries. Returns the answers dropped.
    pub async fn drop_applied(
        &self,
        novel_id: i64,
        sets: &[Vec<String>],
    ) -> Result<usize, AppError> {
        if sets.is_empty() {
            return Ok(0);
        }
        let live: HashSet<String> = self
            .repo
            .entries(novel_id)
            .await?
            .into_iter()
            .map(|e| e.uid)
            .collect();
        let done = |a: &MergeAnswer| {
            sets.iter().any(|set| {
                a.uids.iter().any(|u| set.contains(u))
                    && a.uids.iter().all(|u| set.contains(u) || !live.contains(u))
            })
        };
        let mut dropped = 0;
        for (idx, answers) in self.queue.answers(novel_id).await? {
            let kept: Vec<MergeAnswer> = answers.iter().filter(|a| !done(a)).cloned().collect();
            if kept.len() < answers.len() {
                dropped += answers.len() - kept.len();
                self.queue.set_answers(novel_id, idx, &kept).await?;
            }
        }
        Ok(dropped)
    }

    /// Asks the LLM about the next queued block and keeps the answer; `books` keeps each
    /// book's records between blocks. Returns the book's counts, or None when no block
    /// is left.
    // why: `Chat` blocks on HTTP, so this runs on a worker thread of its own.
    pub async fn work_next(
        &self,
        llm: Arc<dyn Chat>,
        books: &mut HashMap<i64, MergeRecords>,
    ) -> Result<Option<MergeRun>, AppError> {
        let Some(block) = self.queue.claim().await? else {
            return Ok(None);
        };
        let rec = match books.entry(block.novel_id) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(v) => match load_records(&self.repo, &self.facts, block.novel_id).await {
                Ok(rec) => v.insert(rec),
                Err(e) => {
                    self.queue.finish(&block, Err(&e.to_string())).await?;
                    return Ok(Some(self.queue.counts(block.novel_id).await?));
                }
            },
        };
        match self.ask(llm, rec, &block).await {
            Ok(answers) => self.queue.finish(&block, Ok(&answers)).await?,
            Err(AppError::Ai(e)) if e.pauses() => self.queue.hold(&block, &e.to_string()).await?,
            Err(e) => self.queue.finish(&block, Err(&e.to_string())).await?,
        }
        Ok(Some(self.queue.counts(block.novel_id).await?))
    }

    /// Asks about one block; an LLM worth another try is asked again after `waits`.
    async fn ask(
        &self,
        llm: Arc<dyn Chat>,
        rec: &MergeRecords,
        block: &MergeBlock,
    ) -> Result<Vec<MergeAnswer>, AppError> {
        let entries: Vec<&WikiEntry> = block.uids.iter().filter_map(|u| rec.get(u)).collect();
        let mut waits = self.waits.iter();
        loop {
            match ask_block(llm.clone(), rec, &entries, false).await {
                Err(AppError::Ai(e)) if e.retry_later() => match waits.next() {
                    Some(w) => std::thread::sleep(*w),
                    None => return Err(e.into()),
                },
                other => return other,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::{WikiBookSettings, WikiMergeStore};
    use crate::testing::{
        wiki_entry, FakeChapterFactsRepo, FakeChat, FakeMergeQueueRepo, FakeWikiRepo,
    };
    use serde_json::{json, Value};

    type Service = WikiMergeQueueService<FakeWikiRepo, FakeChapterFactsRepo, FakeMergeQueueRepo>;

    fn service() -> Service {
        let repo = FakeWikiRepo::default()
            .with(wiki_entry("a", "character", "Seol-Hwi", "Seol-Hwi"))
            .with(wiki_entry("b", "character", "Seol Hwi", "Tuyết Hui"))
            .with(wiki_entry("p", "place", "Hua", "Hoa Sơn"));
        WikiMergeQueueService::new(
            repo,
            FakeChapterFactsRepo::default(),
            FakeMergeQueueRepo::default(),
        )
        .with_waits(vec![])
    }

    fn llm(replies: Vec<Value>) -> Arc<dyn Chat> {
        Arc::new(FakeChat::new(replies))
    }

    const GROUP: &str = r#"{"groups":[{"ids":[1,2],"keep":1,"name":"Tuyết Huy","why":"một"}]}"#;

    async fn run_all(s: &Service, llm: Arc<dyn Chat>) -> Vec<MergeRun> {
        let mut books = HashMap::new();
        let mut told = Vec::new();
        while let Some(run) = s.work_next(llm.clone(), &mut books).await.unwrap() {
            told.push(run);
        }
        told
    }

    #[tokio::test]
    async fn a_run_cuts_the_wiki_by_kind_and_keeps_the_groups_found() {
        let s = service();
        let run = s.start(1, false).await.unwrap();
        assert_eq!((run.total, run.queued), (2, 2));
        let told = run_all(&s, llm(vec![json!(GROUP), json!(r#"{"groups":[]}"#)])).await;
        assert_eq!(told.len(), 2);
        let run = s.status(1).await.unwrap();
        assert_eq!((run.done, run.groups.len()), (2, 1));
        assert_eq!(run.groups[0].name, "Tuyết Huy");
        // A group set aside is not shown again.
        s.repo.add_skip(1, &run.groups[0].key(), 1).await.unwrap();
        assert!(s.status(1).await.unwrap().groups.is_empty());
    }

    #[tokio::test]
    async fn after_a_chapter_only_new_clashes_are_queued_once() {
        let s = service();
        // Seol-Hwi / Seol Hwi look alike; the place stands alone and is not asked.
        assert_eq!(s.queue_new(1).await.unwrap(), 1);
        assert_eq!(
            s.queue.blocks(1).await.unwrap(),
            vec![vec!["a".to_string(), "b".into()]]
        );
        assert_eq!(s.queue_new(1).await.unwrap(), 0);
        // Asked and answered: still not asked again.
        run_all(&s, llm(vec![json!(GROUP)])).await;
        assert_eq!(s.queue_new(1).await.unwrap(), 0);
        assert_eq!(s.status(1).await.unwrap().groups.len(), 1);
    }

    #[tokio::test]
    async fn a_book_whose_wiki_does_not_learn_is_not_checked() {
        let s = service();
        s.repo.set_auto(1, false).await.unwrap();
        assert_eq!(s.queue_new(1).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn an_unreachable_llm_holds_the_book_and_a_bad_answer_fails_alone() {
        let s = service();
        s.start(1, false).await.unwrap();
        // No reply left is `Empty`: that block fails, the other one waits for the LLM.
        let mut books = HashMap::new();
        s.work_next(llm(vec![]), &mut books).await.unwrap();
        assert_eq!(s.queue.states(1), vec!["failed", "queued"]);
        let run = s
            .work_next(Arc::new(FakeChat::unreachable()), &mut books)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((run.failed, run.paused), (1, 1));
        assert!(run.error.unwrap().starts_with("llm-network"));
        // Starting again carries on with both.
        let run = s.start(1, false).await.unwrap();
        assert_eq!(run.queued, 2);
    }

    #[tokio::test]
    async fn controls_and_recover_move_blocks_between_states() {
        let s = service();
        s.start(1, false).await.unwrap();
        assert_eq!(s.control(1, "pause").await.unwrap().paused, 2);
        assert_eq!(s.recover().await.unwrap(), 0);
        assert_eq!(s.control(1, "resume").await.unwrap().queued, 2);
        assert_eq!(s.hold_all("llm-not-set").await.unwrap()[0].paused, 2);
        assert_eq!(s.recover().await.unwrap(), 2);
        assert_eq!(s.control(1, "clear").await.unwrap().total, 0);
        assert_eq!(s.control(1, "nope").await.unwrap().total, 0);
    }

    #[tokio::test]
    async fn merged_groups_leave_the_run_even_with_another_name() {
        let s = service();
        s.start(1, true).await.unwrap();
        run_all(&s, llm(vec![json!(GROUP), json!(r#"{"groups":[]}"#)])).await;
        assert_eq!(s.drop_applied(1, &[]).await.unwrap(), 0);
        assert_eq!(s.drop_applied(1, &[vec!["p".into()]]).await.unwrap(), 0);
        assert_eq!(
            s.drop_applied(1, &[vec!["b".into(), "a".into()]])
                .await
                .unwrap(),
            1
        );
        assert!(s.status(1).await.unwrap().groups.is_empty());
    }
}
