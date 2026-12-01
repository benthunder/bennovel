use super::{ImportSection, Picture, ShelfRepo, StoredBook};
use crate::shared::AppError;

/// Library books read back for the reader: chapters are listed up front and each
/// chapter's text is read when the reader reaches it.
pub struct ReadService<R: ShelfRepo> {
    repo: R,
}

impl<R: ShelfRepo> ReadService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// The book's chapters. `original` is the sections of its kept PDF/DjVu file:
    /// books imported before page ranges were stored take theirs from it once.
    pub async fn open(
        &self,
        novel_id: i64,
        original: Option<Vec<ImportSection>>,
    ) -> Result<StoredBook, AppError> {
        let mut book =
            self.repo.stored(novel_id).await?.ok_or_else(|| {
                AppError::Invalid(format!("book {novel_id} is not in the library"))
            })?;
        // Those books were cut by page count, so an original now cut by its bookmarks
        // (named sections) does not match their chapters.
        let Some(sections) = original
            .filter(|s| s.len() == book.chapters.len() && s.iter().all(|s| s.label.is_none()))
        else {
            return Ok(book);
        };
        for (chapter, section) in book.chapters.iter_mut().zip(sections) {
            if let (None, Some(pages)) = (chapter.pages, section.pages) {
                self.repo.set_pages(chapter.id, pages).await?;
                chapter.pages = Some(pages);
            }
        }
        Ok(book)
    }

    /// A chapter's paragraphs in the book's language `lang`.
    pub async fn chapter(&self, chapter_id: i64, lang: &str) -> Result<Vec<String>, AppError> {
        self.repo.chapter_text(chapter_id, lang).await
    }

    pub async fn picture(&self, novel_id: i64, key: &str) -> Result<Option<Picture>, AppError> {
        self.repo.picture(novel_id, key).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeShelfRepo;

    fn pages(n: usize, labelled: bool) -> Vec<ImportSection> {
        (0..n as u32)
            .map(|i| ImportSection {
                label: labelled.then(|| format!("Phần {i}")),
                number: None,
                pages: Some([i * 2 + 1, i * 2 + 2]),
            })
            .collect()
    }

    #[tokio::test]
    async fn an_old_book_takes_its_page_ranges_from_the_original_once() {
        let service = ReadService::new(FakeShelfRepo::default().with_book(7, 2));
        let book = service.open(7, Some(pages(2, false))).await.unwrap();
        assert_eq!(book.chapters[1].pages, Some([3, 4]));
        assert_eq!(service.repo.pages_set(), 2);
        service.open(7, Some(pages(2, false))).await.unwrap();
        assert_eq!(service.repo.pages_set(), 2);
    }

    #[tokio::test]
    async fn an_original_cut_another_way_is_not_used() {
        let service = ReadService::new(FakeShelfRepo::default().with_book(7, 2));
        let labelled = service.open(7, Some(pages(2, true))).await.unwrap();
        assert_eq!(labelled.chapters[0].pages, None);
        service.open(7, Some(pages(3, false))).await.unwrap();
        assert_eq!(service.repo.pages_set(), 0);
    }

    #[tokio::test]
    async fn a_missing_book_is_an_error() {
        let service = ReadService::new(FakeShelfRepo::default());
        assert!(service.open(1, None).await.is_err());
    }
}
