use crate::shared::AppError;

/// Outbound port: an opened original (PDF/DjVu) read page by page.
// why: sync, as the readers (Pdfium, DjVu) are blocking libraries.
pub trait ScanSource: Send {
    /// Each chapter's first and last page; None for one that is not pages.
    fn chapters(&self) -> Vec<Option<[u32; 2]>>;

    /// Page `page`'s text layer, if it has one.
    fn page_text(&mut self, page: u32) -> Result<Option<String>, AppError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeScanSource;

    #[test]
    fn the_shared_fake_implements_the_port() {
        let mut s = FakeScanSource::new(vec![[1, 2]], &[2]);
        assert_eq!(s.chapters(), vec![Some([1, 2])]);
        assert_eq!(s.page_text(2).unwrap().unwrap().trim(), "2");
    }
}
