use bennovel_book_files::BookSource;
use bennovel_core::modules::ocr::ScanSource;
use bennovel_core::shared::AppError;

/// `ScanSource` over an opened book (PDF/DjVu reader).
pub struct BookScanSource(pub Box<dyn BookSource>);

impl ScanSource for BookScanSource {
    fn chapters(&self) -> Vec<Option<[u32; 2]>> {
        self.0.sections().into_iter().map(|s| s.pages).collect()
    }

    fn page_text(&mut self, page: u32) -> Result<Option<String>, AppError> {
        self.0
            .page_text(page)
            .map_err(|e| AppError::Other(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::ScannedBook;

    #[test]
    fn lists_the_chapters_page_ranges_and_their_text() {
        let mut source = BookScanSource(Box::new(ScannedBook));
        assert_eq!(source.chapters(), vec![Some([1, 2]), Some([3, 4])]);
        assert_eq!(source.page_text(3).unwrap().as_deref(), Some("  12 "));
    }
}
