use super::{OcrPage, OcrProgress, OcrRepo, OcrTask, ScannedBooks};
use crate::shared::{pdf_pages_to_paragraphs, word_count, AppError};

/// Fewer letters than this on a page means it is a scan (page numbers and running
/// heads alone don't count as a text layer).
const MIN_LETTERS: usize = 40;

/// Pixel width pages are drawn at for Tesseract (about 200 dpi for A5–A4 pages).
pub const OCR_WIDTH: u32 = 1700;

fn is_scan(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphabetic()).count() < MIN_LETTERS
}

/// Finds the chapters made of scanned pages and keeps the text the app read in them.
pub struct OcrService<R: OcrRepo, B: ScannedBooks> {
    repo: R,
    books: B,
}

impl<R: OcrRepo, B: ScannedBooks> OcrService<R, B> {
    pub fn new(repo: R, books: B) -> Self {
        Self { repo, books }
    }

    /// Queues the books that have a kept original and were never checked.
    async fn queue_new(&self) -> Result<(), AppError> {
        for id in self.books.kept() {
            if self.repo.progress(id).await?.is_none() {
                self.repo.set_progress(id, OcrProgress::At(0)).await?;
            }
        }
        Ok(())
    }

    /// The next chapter with scanned pages, skipping (and marking as checked) chapters
    /// whose pages all have text.
    pub async fn next(&self) -> Result<Option<OcrTask>, AppError> {
        self.queue_new().await?;
        for (novel_id, from) in self.repo.queued().await? {
            let title = self.repo.title(novel_id).await?;
            let (Some(title), Some(mut source)) = (title, self.books.open(novel_id)) else {
                // Deleted, or the original can't be opened (no Pdfium): nothing to do.
                self.repo.set_progress(novel_id, OcrProgress::Done).await?;
                continue;
            };
            let chapters = source.chapters();
            for (index, range) in chapters.iter().enumerate().skip(from) {
                let Some([first, last]) = range else {
                    continue;
                };
                let mut pages = Vec::new();
                for page in *first..=*last {
                    let text = source.page_text(page)?.unwrap_or_default();
                    pages.push(OcrPage {
                        page,
                        ocr: is_scan(&text),
                        text,
                    });
                }
                if pages.iter().any(|p| p.ocr) {
                    return Ok(Some(OcrTask {
                        novel_id,
                        title,
                        index,
                        chapters: chapters.len(),
                        pages,
                    }));
                }
                let at = OcrProgress::At(index + 1);
                self.repo.set_progress(novel_id, at).await?;
            }
            self.repo.set_progress(novel_id, OcrProgress::Done).await?;
        }
        Ok(None)
    }

    /// Replaces chapter `index`'s text with `pages` (each page's text, in order) and
    /// moves the book on to the next chapter.
    pub async fn save(
        &self,
        novel_id: i64,
        index: usize,
        chapters: usize,
        pages: &[String],
    ) -> Result<(), AppError> {
        let paragraphs = pdf_pages_to_paragraphs(pages);
        let words = paragraphs.iter().map(|p| word_count(p)).sum();
        let next = OcrProgress::after(index, chapters);
        self.repo
            .save_chapter(novel_id, index as i64 + 1, &paragraphs, words, next)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeOcrRepo, FakeScannedBooks};

    /// Book 7: two chapters of two pages, page 3 a scan.
    fn service() -> OcrService<FakeOcrRepo, FakeScannedBooks> {
        OcrService::new(
            FakeOcrRepo::default().with_book(7, "Sách"),
            FakeScannedBooks::default().with(7, vec![[1, 2], [3, 4]], &[3]),
        )
    }

    #[tokio::test]
    async fn finds_scanned_pages_and_saves_their_text() {
        let s = service();
        let task = s.next().await.unwrap().unwrap();
        assert_eq!((task.novel_id, task.index, task.chapters), (7, 1, 2));
        assert_eq!(task.title, "Sách");
        let ocr: Vec<bool> = task.pages.iter().map(|p| p.ocr).collect();
        assert_eq!(ocr, [true, false]);
        // Chapter 1 had text on every page and is not asked again.
        assert_eq!(s.repo.progress(7).await.unwrap(), Some(OcrProgress::At(1)));
        let pages = ["Dòng một\ncủa trang ba.".to_string(), "Trang bốn.".into()];
        s.save(7, 1, 2, &pages).await.unwrap();
        let (number, paragraphs) = s.repo.saved(7).unwrap();
        assert_eq!(number, 2);
        assert_eq!(paragraphs, ["Dòng một của trang ba.", "Trang bốn."]);
        assert!(s.next().await.unwrap().is_none());
        assert_eq!(s.repo.progress(7).await.unwrap(), Some(OcrProgress::Done));
    }

    #[tokio::test]
    async fn a_deleted_book_is_marked_checked() {
        let s = OcrService::new(
            FakeOcrRepo::default(),
            FakeScannedBooks::default().with(9, vec![[1, 1]], &[1]),
        );
        assert!(s.next().await.unwrap().is_none());
        assert_eq!(s.repo.progress(9).await.unwrap(), Some(OcrProgress::Done));
    }
}
