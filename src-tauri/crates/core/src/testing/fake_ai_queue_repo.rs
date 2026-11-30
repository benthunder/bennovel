use crate::modules::translate::queue_tally::tally;
use crate::modules::translate::{AiJob, AiQueueRepo, JobRow, QueueProgress};
use crate::shared::AppError;
use std::collections::HashMap;
use std::sync::Mutex;

/// A queue row: the job, its status and error, and when its request came.
type Row = (AiJob, String, Option<String>, i64);

/// In-memory `AiQueueRepo`: books with their chapters in reading order (every chapter
/// has text and none is translated), titled "Book <id>".
#[derive(Default)]
pub struct FakeAiQueueRepo {
    chapters: HashMap<i64, Vec<i64>>,
    rows: Mutex<Vec<Row>>,
}

impl FakeAiQueueRepo {
    pub fn with_chapters(mut self, novel_id: i64, ids: &[i64]) -> Self {
        self.chapters.insert(novel_id, ids.to_vec());
        self
    }

    fn order(&self, job: &AiJob) -> usize {
        let ids = self.chapters.get(&job.novel_id);
        ids.and_then(|c| c.iter().position(|&id| id == job.chapter_id))
            .unwrap_or_default()
    }

    /// Sets `status` and `error` on the rows `keep` picks; returns how many.
    fn set(&self, keep: impl Fn(&Row) -> bool, status: &str, error: Option<&str>) -> usize {
        let mut rows = self.rows.lock().unwrap();
        let mut n = 0;
        for row in rows.iter_mut().filter(|r| keep(r)) {
            row.1 = status.into();
            row.2 = error.map(str::to_string);
            n += 1;
        }
        n
    }
}

impl AiQueueRepo for FakeAiQueueRepo {
    async fn enqueue(
        &self,
        novel_id: i64,
        from_index: usize,
        lang: &str,
        style: &str,
        glossary: bool,
        now: i64,
    ) -> Result<usize, AppError> {
        let same = |j: &AiJob| j.novel_id == novel_id && j.lang == lang && j.style == style;
        let mut rows = self.rows.lock().unwrap();
        rows.retain(|(j, s, _, _)| !(same(j) && (s == "done" || s == "failed")));
        for row in rows
            .iter_mut()
            .filter(|(j, s, _, _)| same(j) && s == "paused")
        {
            row.1 = "queued".into();
            row.2 = None;
        }
        let ids = self.chapters.get(&novel_id).cloned().unwrap_or_default();
        let mut added = 0;
        for chapter_id in ids.into_iter().skip(from_index) {
            let here = rows.iter().any(|(j, _, _, _)| {
                j.chapter_id == chapter_id && j.lang == lang && j.style == style
            });
            if here {
                continue;
            }
            let id = rows.iter().map(|(j, ..)| j.id).max().unwrap_or(0) + 1;
            let job = AiJob {
                id,
                novel_id,
                chapter_id,
                lang: lang.into(),
                style: style.into(),
                glossary,
            };
            rows.push((job, "queued".into(), None, now));
            added += 1;
        }
        Ok(added)
    }

    async fn claim(&self) -> Result<Option<AiJob>, AppError> {
        let next = {
            let rows = self.rows.lock().unwrap();
            rows.iter()
                .filter(|(_, s, _, _)| s == "queued")
                .min_by_key(|(j, _, _, at)| (*at, self.order(j)))
                .map(|(j, ..)| j.clone())
        };
        if let Some(job) = &next {
            self.set(|(j, ..)| j.id == job.id, "running", None);
        }
        Ok(next)
    }

    async fn finish(&self, id: i64, error: Option<&str>) -> Result<(), AppError> {
        let status = if error.is_some() { "failed" } else { "done" };
        self.set(|(j, ..)| j.id == id, status, error);
        Ok(())
    }

    async fn hold(&self, id: i64, error: &str) -> Result<(), AppError> {
        self.set(
            |(j, s, ..)| j.id == id || s == "queued",
            "paused",
            Some(error),
        );
        Ok(())
    }

    async fn set_paused(&self, id: i64) -> Result<(), AppError> {
        self.set(|(j, s, ..)| j.id == id && s == "running", "paused", None);
        Ok(())
    }

    async fn recover(&self) -> Result<usize, AppError> {
        let held = |(_, s, e, _): &Row| s == "running" || (s == "paused" && e.is_some());
        Ok(self.set(held, "queued", None))
    }

    async fn requeue(&self, novel_id: i64, states: &[&str]) -> Result<usize, AppError> {
        let keep = |(j, s, ..): &Row| j.novel_id == novel_id && states.contains(&s.as_str());
        Ok(self.set(keep, "queued", None))
    }

    async fn pause(&self, novel_id: i64) -> Result<usize, AppError> {
        let keep = |(j, s, ..): &Row| j.novel_id == novel_id && s == "queued";
        Ok(self.set(keep, "paused", None))
    }

    async fn remove(&self, novel_id: i64, states: Option<&[&str]>) -> Result<usize, AppError> {
        let mut rows = self.rows.lock().unwrap();
        let before = rows.len();
        rows.retain(|(j, s, ..)| {
            j.novel_id != novel_id || states.is_some_and(|st| !st.contains(&s.as_str()))
        });
        Ok(before - rows.len())
    }

    async fn progress(&self, novel_id: Option<i64>) -> Result<Vec<QueueProgress>, AppError> {
        let rows: Vec<JobRow> = self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|(j, ..)| novel_id.is_none_or(|n| n == j.novel_id))
            .map(|(j, s, e, at)| JobRow {
                novel_id: j.novel_id,
                lang: j.lang.clone(),
                style: j.style.clone(),
                status: s.clone(),
                error: e.clone(),
                created_at: *at,
            })
            .collect();
        Ok(tally(&rows, novel_id.is_none()))
    }

    async fn title(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        Ok(self
            .chapters
            .contains_key(&novel_id)
            .then(|| format!("Book {novel_id}")))
    }

    async fn chapter_index(&self, chapter_id: i64) -> Result<i64, AppError> {
        Ok(self
            .chapters
            .values()
            .find_map(|ids| ids.iter().position(|&id| id == chapter_id))
            .unwrap_or_default() as i64)
    }
}
