use super::FakeScanSource;
use crate::modules::ocr::{ScanSource, ScannedBooks};
use std::collections::BTreeMap;

/// `ScannedBooks` holding fake originals by book id.
#[derive(Default)]
pub struct FakeScannedBooks {
    books: BTreeMap<i64, FakeScanSource>,
}

impl FakeScannedBooks {
    /// Book `novel_id` kept with chapters of these page ranges, `scans` its scanned pages.
    pub fn with(mut self, novel_id: i64, chapters: Vec<[u32; 2]>, scans: &[u32]) -> Self {
        self.books
            .insert(novel_id, FakeScanSource::new(chapters, scans));
        self
    }
}

impl ScannedBooks for FakeScannedBooks {
    fn kept(&self) -> Vec<i64> {
        self.books.keys().copied().collect()
    }

    fn open(&self, novel_id: i64) -> Option<Box<dyn ScanSource>> {
        let source = self.books.get(&novel_id)?.clone();
        Some(Box::new(source))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_no_book() {
        assert!(FakeScannedBooks::default().kept().is_empty());
    }
}
