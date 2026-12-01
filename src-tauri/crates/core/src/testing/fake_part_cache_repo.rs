use crate::modules::translate::{ChapterVersion, PartCacheRepo};
use crate::shared::AppError;
use std::collections::HashMap;
use std::sync::Mutex;

/// In-memory `PartCacheRepo`.
#[derive(Default)]
pub struct FakePartCacheRepo {
    parts: Mutex<HashMap<(ChapterVersion, String), String>>,
}

impl PartCacheRepo for FakePartCacheRepo {
    async fn part(&self, at: &ChapterVersion, part: &str) -> Result<Option<String>, AppError> {
        let key = (at.clone(), part.to_string());
        Ok(self.parts.lock().unwrap().get(&key).cloned())
    }

    async fn put_part(
        &self,
        at: &ChapterVersion,
        part: &str,
        reply: &str,
        _now: i64,
    ) -> Result<(), AppError> {
        let key = (at.clone(), part.to_string());
        self.parts.lock().unwrap().insert(key, reply.to_string());
        Ok(())
    }

    async fn clear_parts(&self, at: &ChapterVersion) -> Result<(), AppError> {
        self.parts.lock().unwrap().retain(|(v, _), _| v != at);
        Ok(())
    }
}
