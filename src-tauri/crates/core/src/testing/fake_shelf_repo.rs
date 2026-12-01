use crate::modules::books::{Picture, ShelfRepo, StoredBook, StoredChapter};
use crate::shared::AppError;
use std::sync::Mutex;

/// In-memory `ShelfRepo` of one book whose chapter `i` reads "Chương i.".
#[derive(Default)]
pub struct FakeShelfRepo {
    book: Mutex<Option<StoredBook>>,
    pages_set: Mutex<usize>,
}

impl FakeShelfRepo {
    /// Book `novel_id` of `chapters` chapters (ids 1..), without page ranges.
    pub fn with_book(self, novel_id: i64, chapters: i64) -> Self {
        let chapters = (1..=chapters)
            .map(|id| StoredChapter {
                id,
                title: String::new(),
                number: None,
                pages: None,
            })
            .collect();
        *self.book.lock().unwrap() = Some(StoredBook {
            novel_id,
            title: "Sách".into(),
            lang: "vi".into(),
            format: None,
            chapters,
        });
        self
    }

    /// How many page ranges were kept.
    pub fn pages_set(&self) -> usize {
        *self.pages_set.lock().unwrap()
    }
}

impl ShelfRepo for FakeShelfRepo {
    async fn stored(&self, novel_id: i64) -> Result<Option<StoredBook>, AppError> {
        let book = self.book.lock().unwrap().clone();
        Ok(book.filter(|b| b.novel_id == novel_id))
    }

    async fn set_pages(&self, chapter_id: i64, pages: [u32; 2]) -> Result<(), AppError> {
        let mut book = self.book.lock().unwrap();
        let chapters = book.iter_mut().flat_map(|b| b.chapters.iter_mut());
        for c in chapters.filter(|c| c.id == chapter_id) {
            c.pages = Some(pages);
        }
        *self.pages_set.lock().unwrap() += 1;
        Ok(())
    }

    async fn chapter_text(&self, chapter_id: i64, _lang: &str) -> Result<Vec<String>, AppError> {
        Ok(vec![format!("Chương {chapter_id}.")])
    }

    async fn picture(&self, _novel_id: i64, _key: &str) -> Result<Option<Picture>, AppError> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_each_chapter_by_id() {
        let repo = FakeShelfRepo::default().with_book(1, 1);
        assert_eq!(repo.chapter_text(1, "vi").await.unwrap(), ["Chương 1."]);
    }
}
