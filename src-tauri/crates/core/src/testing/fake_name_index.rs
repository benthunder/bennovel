use crate::modules::wiki::NameIndex;
use crate::shared::AppError;
use std::sync::Mutex;

/// Records each `reindex` call as (novel_id, lang), and each `move_entry` as (from, into).
#[derive(Default)]
pub struct FakeNameIndex {
    calls: Mutex<Vec<(i64, String)>>,
    moves: Mutex<Vec<(String, String)>>,
}

impl FakeNameIndex {
    pub fn calls(&self) -> Vec<(i64, String)> {
        self.calls.lock().unwrap().clone()
    }

    pub fn moves(&self) -> Vec<(String, String)> {
        self.moves.lock().unwrap().clone()
    }
}

impl NameIndex for FakeNameIndex {
    async fn reindex(&self, novel_id: i64, lang: &str) -> Result<(), AppError> {
        self.calls.lock().unwrap().push((novel_id, lang.into()));
        Ok(())
    }

    async fn move_entry(&self, from: &str, into: &str) -> Result<(), AppError> {
        self.moves.lock().unwrap().push((from.into(), into.into()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn records_calls() {
        let names = FakeNameIndex::default();
        names.reindex(3, "vi").await.unwrap();
        assert_eq!(names.calls(), vec![(3, "vi".to_string())]);
    }
}
