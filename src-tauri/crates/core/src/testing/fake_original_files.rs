use crate::modules::books::{OriginalFiles, StagedOriginal};
use crate::shared::AppError;
use std::sync::Mutex;

/// `OriginalFiles` that records which originals were removed, kept and discarded.
#[derive(Default)]
pub struct FakeOriginalFiles {
    removed: Mutex<Vec<i64>>,
    kept: Mutex<Vec<(String, i64)>>,
    discarded: Mutex<Vec<String>>,
}

impl FakeOriginalFiles {
    pub fn removed(&self) -> Vec<i64> {
        self.removed.lock().unwrap().clone()
    }

    /// (staged path, book id) of each kept original.
    pub fn kept(&self) -> Vec<(String, i64)> {
        self.kept.lock().unwrap().clone()
    }

    pub fn discarded(&self) -> Vec<String> {
        self.discarded.lock().unwrap().clone()
    }
}

impl OriginalFiles for FakeOriginalFiles {
    fn remove(&self, novel_id: i64) {
        self.removed.lock().unwrap().push(novel_id);
    }

    fn keep(&self, staged: &StagedOriginal, novel_id: i64) -> Result<(), AppError> {
        self.kept
            .lock()
            .unwrap()
            .push((staged.path.clone(), novel_id));
        Ok(())
    }

    fn discard(&self, staged: &StagedOriginal) {
        self.discarded.lock().unwrap().push(staged.path.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_nothing_recorded() {
        let files = FakeOriginalFiles::default();
        assert!(files.removed().is_empty() && files.kept().is_empty());
        assert!(files.discarded().is_empty());
    }
}
