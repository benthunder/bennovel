use crate::modules::wiki::{MergeAnswer, MergeBlock, MergeQueueRepo, MergeRun};
use crate::shared::AppError;
use std::sync::Mutex;

#[derive(Clone)]
struct Row {
    block: MergeBlock,
    state: String,
    answers: Option<Vec<MergeAnswer>>,
    error: Option<String>,
}

/// In-memory `MergeQueueRepo`; blocks are claimed in the order they were added.
#[derive(Default)]
pub struct FakeMergeQueueRepo {
    rows: Mutex<Vec<Row>>,
}

impl FakeMergeQueueRepo {
    /// The state of each block of the book, by idx.
    pub fn states(&self, novel_id: i64) -> Vec<String> {
        let rows = self.rows.lock().unwrap();
        rows.iter()
            .filter(|r| r.block.novel_id == novel_id)
            .map(|r| r.state.clone())
            .collect()
    }

    fn edit(&self, keep: impl Fn(&Row) -> bool, f: impl Fn(&mut Row)) -> usize {
        let mut n = 0;
        for r in self.rows.lock().unwrap().iter_mut().filter(|r| keep(r)) {
            f(r);
            n += 1;
        }
        n
    }
}

impl MergeQueueRepo for FakeMergeQueueRepo {
    async fn left(&self, novel_id: i64) -> Result<i64, AppError> {
        let rows = self.rows.lock().unwrap();
        Ok(rows
            .iter()
            .filter(|r| r.block.novel_id == novel_id && r.state != "done")
            .count() as i64)
    }

    async fn replace(
        &self,
        novel_id: i64,
        blocks: &[Vec<String>],
        _at: i64,
    ) -> Result<(), AppError> {
        let mut rows = self.rows.lock().unwrap();
        rows.retain(|r| r.block.novel_id != novel_id);
        rows.extend(blocks.iter().enumerate().map(|(i, uids)| Row {
            block: MergeBlock {
                novel_id,
                idx: i as i64,
                uids: uids.clone(),
            },
            state: "queued".into(),
            answers: None,
            error: None,
        }));
        Ok(())
    }

    async fn add(&self, novel_id: i64, blocks: &[Vec<String>], _at: i64) -> Result<(), AppError> {
        let mut rows = self.rows.lock().unwrap();
        let next = rows
            .iter()
            .filter(|r| r.block.novel_id == novel_id)
            .map(|r| r.block.idx + 1)
            .max()
            .unwrap_or(0);
        rows.extend(blocks.iter().enumerate().map(|(i, uids)| Row {
            block: MergeBlock {
                novel_id,
                idx: next + i as i64,
                uids: uids.clone(),
            },
            state: "queued".into(),
            answers: None,
            error: None,
        }));
        Ok(())
    }

    async fn blocks(&self, novel_id: i64) -> Result<Vec<Vec<String>>, AppError> {
        let rows = self.rows.lock().unwrap();
        Ok(rows
            .iter()
            .filter(|r| r.block.novel_id == novel_id)
            .map(|r| r.block.uids.clone())
            .collect())
    }

    async fn requeue(&self, novel_id: i64, states: &[&str]) -> Result<usize, AppError> {
        Ok(self.edit(
            |r| r.block.novel_id == novel_id && states.contains(&r.state.as_str()),
            |r| {
                r.state = "queued".into();
                r.error = None;
            },
        ))
    }

    async fn pause(&self, novel_id: i64) -> Result<usize, AppError> {
        Ok(self.edit(
            |r| r.block.novel_id == novel_id && r.state == "queued",
            |r| {
                r.state = "paused".into();
                r.error = None;
            },
        ))
    }

    async fn clear(&self, novel_id: i64) -> Result<usize, AppError> {
        let mut rows = self.rows.lock().unwrap();
        let before = rows.len();
        rows.retain(|r| r.block.novel_id != novel_id);
        Ok(before - rows.len())
    }

    async fn claim(&self) -> Result<Option<MergeBlock>, AppError> {
        let mut rows = self.rows.lock().unwrap();
        Ok(rows.iter_mut().find(|r| r.state == "queued").map(|r| {
            r.state = "running".into();
            r.block.clone()
        }))
    }

    async fn finish(
        &self,
        block: &MergeBlock,
        answer: Result<&[MergeAnswer], &str>,
    ) -> Result<(), AppError> {
        self.edit(
            |r| {
                r.block.novel_id == block.novel_id
                    && r.block.idx == block.idx
                    && r.state == "running"
            },
            |r| match answer {
                Ok(a) => {
                    r.state = "done".into();
                    r.answers = Some(a.to_vec());
                }
                Err(e) => {
                    r.state = "failed".into();
                    r.error = Some(e.to_string());
                }
            },
        );
        Ok(())
    }

    async fn hold(&self, block: &MergeBlock, error: &str) -> Result<(), AppError> {
        self.edit(
            |r| {
                r.block.novel_id == block.novel_id
                    && ((r.block.idx == block.idx && r.state == "running") || r.state == "queued")
            },
            |r| {
                r.state = "paused".into();
                r.error = Some(error.to_string());
            },
        );
        Ok(())
    }

    async fn hold_all(&self, error: &str) -> Result<Vec<i64>, AppError> {
        let mut books = Vec::new();
        for r in self
            .rows
            .lock()
            .unwrap()
            .iter_mut()
            .filter(|r| r.state == "queued")
        {
            r.state = "paused".into();
            r.error = Some(error.to_string());
            if !books.contains(&r.block.novel_id) {
                books.push(r.block.novel_id);
            }
        }
        Ok(books)
    }

    async fn recover(&self) -> Result<usize, AppError> {
        Ok(self.edit(
            |r| r.state == "running" || (r.state == "paused" && r.error.is_some()),
            |r| {
                r.state = "queued".into();
                r.error = None;
            },
        ))
    }

    async fn counts(&self, novel_id: i64) -> Result<MergeRun, AppError> {
        let rows = self.rows.lock().unwrap();
        let mine: Vec<&Row> = rows
            .iter()
            .filter(|r| r.block.novel_id == novel_id)
            .collect();
        let n = |s: &str| mine.iter().filter(|r| r.state == s).count() as i64;
        let error_of = |s: &str| {
            mine.iter()
                .filter(|r| r.state == s)
                .find_map(|r| r.error.clone())
        };
        Ok(MergeRun {
            novel_id,
            total: mine.len() as i64,
            done: n("done"),
            failed: n("failed"),
            queued: n("queued"),
            running: n("running"),
            paused: n("paused"),
            error: error_of("paused").or_else(|| error_of("failed")),
            groups: vec![],
        })
    }

    async fn answers(&self, novel_id: i64) -> Result<Vec<(i64, Vec<MergeAnswer>)>, AppError> {
        let rows = self.rows.lock().unwrap();
        Ok(rows
            .iter()
            .filter(|r| r.block.novel_id == novel_id && r.state == "done")
            .map(|r| (r.block.idx, r.answers.clone().unwrap_or_default()))
            .collect())
    }

    async fn set_answers(
        &self,
        novel_id: i64,
        idx: i64,
        answers: &[MergeAnswer],
    ) -> Result<(), AppError> {
        self.edit(
            |r| r.block.novel_id == novel_id && r.block.idx == idx,
            |r| r.answers = Some(answers.to_vec()),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn add_numbers_after_the_run_and_blocks_lists_them() {
        let q = FakeMergeQueueRepo::default();
        q.replace(1, &[vec!["a".into()]], 0).await.unwrap();
        q.add(1, &[vec!["b".into()]], 0).await.unwrap();
        assert_eq!(
            q.blocks(1).await.unwrap(),
            vec![vec!["a".to_string()], vec!["b".into()]]
        );
        assert_eq!(q.claim().await.unwrap().unwrap().idx, 0);
        assert_eq!(q.claim().await.unwrap().unwrap().idx, 1);
    }

    #[tokio::test]
    async fn claims_in_order_and_counts_by_state() {
        let q = FakeMergeQueueRepo::default();
        q.replace(1, &[vec!["a".into()], vec!["b".into()]], 0)
            .await
            .unwrap();
        let b = q.claim().await.unwrap().unwrap();
        assert_eq!(b.idx, 0);
        q.finish(&b, Err("bad")).await.unwrap();
        let c = q.counts(1).await.unwrap();
        assert_eq!((c.total, c.failed, c.queued), (2, 1, 1));
        assert_eq!(c.error.as_deref(), Some("bad"));
    }
}
