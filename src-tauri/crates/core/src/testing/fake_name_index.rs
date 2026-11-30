use crate::modules::wiki::NameIndex;
use crate::shared::AppError;
use std::sync::Mutex;

/// Records each `reindex` call as (novel_id, lang).
#[derive(Default)]
pub struct FakeNameIndex {
    calls: Mutex<Vec<(i64, String)>>,
}

impl FakeNameIndex {
    pub fn calls(&self) -> Vec<(i64, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl NameIndex for FakeNameIndex {
    async fn reindex(&self, novel_id: i64, lang: &str) -> Result<(), AppError> {
        self.calls.lock().unwrap().push((novel_id, lang.into()));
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
