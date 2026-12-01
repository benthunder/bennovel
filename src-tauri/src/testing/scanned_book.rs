use bennovel_book_files::{image::Image, BookError, BookSource, Section, SectionMeta};

/// A PDF-like book of two chapters of two pages; page 3 is a scan.
pub struct ScannedBook;

impl BookSource for ScannedBook {
    fn title(&self) -> Option<String> {
        None
    }

    fn sections(&self) -> Vec<SectionMeta> {
        [[1, 2], [3, 4]]
            .into_iter()
            .map(|p| SectionMeta {
                label: None,
                pages: Some(p),
                number: None,
            })
            .collect()
    }

    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        Ok(Section {
            index,
            paragraphs: vec![],
        })
    }

    fn render_page(&mut self, page: u32, _width: u32) -> Result<Image, BookError> {
        Err(BookError::NoImage(format!("page {page}")))
    }

    fn page_text(&mut self, page: u32) -> Result<Option<String>, BookError> {
        Ok(Some(match page {
            3 => "  12 ".into(),
            _ => format!("Trang {page} có lớp chữ đầy đủ, đủ dài để không phải nhận dạng lại."),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_two_chapters_of_pages() {
        assert_eq!(ScannedBook.sections().len(), 2);
    }
}
