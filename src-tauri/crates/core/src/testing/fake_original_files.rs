use crate::modules::books::OriginalFiles;
use std::sync::Mutex;

/// `OriginalFiles` that only records which books' originals were removed.
#[derive(Default)]
pub struct FakeOriginalFiles {
    removed: Mutex<Vec<i64>>,
}

impl FakeOriginalFiles {
    pub fn removed(&self) -> Vec<i64> {
        self.removed.lock().unwrap().clone()
    }
}

impl OriginalFiles for FakeOriginalFiles {
    fn remove(&self, novel_id: i64) {
        self.removed.lock().unwrap().push(novel_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_nothing_removed() {
        assert!(FakeOriginalFiles::default().removed().is_empty());
    }
}
