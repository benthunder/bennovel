use crate::modules::ocr::{OcrProgress, OcrRepo};
use crate::shared::AppError;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// In-memory `OcrRepo`: books' titles, progress, and the chapters saved.
#[derive(Default)]
pub struct FakeOcrRepo {
    titles: BTreeMap<i64, String>,
    progress: Mutex<BTreeMap<i64, OcrProgress>>,
    saved: Mutex<BTreeMap<i64, (i64, Vec<String>)>>,
}

impl FakeOcrRepo {
    pub fn with_book(mut self, novel_id: i64, title: &str) -> Self {
        self.titles.insert(novel_id, title.into());
        self
    }

    /// The last chapter saved for a book: its number and paragraphs.
    pub fn saved(&self, novel_id: i64) -> Option<(i64, Vec<String>)> {
        self.saved.lock().unwrap().get(&novel_id).cloned()
    }
}

impl OcrRepo for FakeOcrRepo {
    async fn progress(&self, novel_id: i64) -> Result<Option<OcrProgress>, AppError> {
        Ok(self.progress.lock().unwrap().get(&novel_id).copied())
    }

    async fn set_progress(&self, novel_id: i64, progress: OcrProgress) -> Result<(), AppError> {
        self.progress.lock().unwrap().insert(novel_id, progress);
        Ok(())
    }

    async fn queued(&self) -> Result<Vec<(i64, usize)>, AppError> {
        let all = self.progress.lock().unwrap();
        Ok(all
            .iter()
            .filter_map(|(id, p)| match p {
                OcrProgress::At(i) => Some((*id, *i)),
                OcrProgress::Done => None,
            })
            .collect())
    }

    async fn title(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        Ok(self.titles.get(&novel_id).cloned())
    }

    async fn save_chapter(
        &self,
        novel_id: i64,
        number: i64,
        paragraphs: &[String],
        _words: i64,
        next: OcrProgress,
    ) -> Result<(), AppError> {
        let chapter = (number, paragraphs.to_vec());
        self.saved.lock().unwrap().insert(novel_id, chapter);
        self.set_progress(novel_id, next).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lists_only_the_books_still_to_check() {
        let repo = FakeOcrRepo::default();
        repo.set_progress(1, OcrProgress::At(2)).await.unwrap();
        repo.set_progress(2, OcrProgress::Done).await.unwrap();
        assert_eq!(repo.queued().await.unwrap(), vec![(1, 2)]);
    }
}
