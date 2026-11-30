use crate::modules::translate::parts::PartStore;
use crate::shared::AppError;
use std::collections::HashMap;
use std::sync::Mutex;

/// In-memory `PartStore`: replies by key, and each part placed in the draft.
#[derive(Default)]
pub struct FakePartStore {
    replies: Mutex<HashMap<String, String>>,
    placed: Mutex<Vec<(usize, Vec<String>)>>,
}

impl FakePartStore {
    /// The parts placed so far, as (first block, paragraphs).
    pub fn placed(&self) -> Vec<(usize, Vec<String>)> {
        self.placed.lock().unwrap().clone()
    }
}

impl PartStore for FakePartStore {
    async fn get(&self, key: &str) -> Result<Option<String>, AppError> {
        Ok(self.replies.lock().unwrap().get(key).cloned())
    }

    async fn put(&self, key: &str, reply: &str) -> Result<(), AppError> {
        self.replies
            .lock()
            .unwrap()
            .insert(key.into(), reply.into());
        Ok(())
    }

    async fn place(&self, start: usize, blocks: &[String]) -> Result<(), AppError> {
        self.placed.lock().unwrap().push((start, blocks.to_vec()));
        Ok(())
    }
}
