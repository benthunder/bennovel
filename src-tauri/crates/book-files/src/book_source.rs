use crate::{image, BookError, Section, SectionMeta};

/// Reads sections of one book straight from its file.
pub trait BookSource: Send {
    fn title(&self) -> Option<String>;

    /// Author(s) named by the book, comma-separated.
    fn author(&self) -> Option<String> {
        None
    }

    /// The book's blurb as plain text (paragraphs separated by blank lines).
    fn description(&self) -> Option<String> {
        None
    }

    /// The cover picture, when the book has one.
    fn cover(&mut self) -> Option<image::Image> {
        None
    }
    fn sections(&self) -> Vec<SectionMeta>;
    fn load(&mut self, index: usize) -> Result<Section, BookError>;

    /// Bytes of a picture named by an image paragraph of a loaded section.
    fn image(&mut self, key: &str) -> Result<image::Image, BookError> {
        Err(BookError::NoImage(key.to_string()))
    }

    /// Whether whole pages can be shown as pictures (`render_page`).
    fn page_images(&self) -> bool {
        false
    }

    /// Chapter title found while loading section `index` (folder imports read it from
    /// the first lines of each file), for sections listed without a label.
    fn section_title(&self, _index: usize) -> Option<String> {
        None
    }

    /// Page `page` (1-based) drawn `width` pixels wide.
    fn render_page(&mut self, page: u32, _width: u32) -> Result<image::Image, BookError> {
        Err(BookError::NoImage(format!("page {page}")))
    }

    /// The text layer of page `page` (1-based), empty when the page has none (a scan).
    /// `None` for books not laid out as pages.
    fn page_text(&mut self, _page: u32) -> Result<Option<String>, BookError> {
        Ok(None)
    }
}

/// A borrowed book reads as the book itself, so one taking ownership of a source
/// (`Box<dyn BookSource + '_>`) can be handed a borrow.
impl<T: BookSource + ?Sized> BookSource for &mut T {
    fn title(&self) -> Option<String> {
        (**self).title()
    }
    fn author(&self) -> Option<String> {
        (**self).author()
    }
    fn description(&self) -> Option<String> {
        (**self).description()
    }
    fn cover(&mut self) -> Option<image::Image> {
        (**self).cover()
    }
    fn sections(&self) -> Vec<SectionMeta> {
        (**self).sections()
    }
    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        (**self).load(index)
    }
    fn image(&mut self, key: &str) -> Result<image::Image, BookError> {
        (**self).image(key)
    }
    fn page_images(&self) -> bool {
        (**self).page_images()
    }
    fn section_title(&self, index: usize) -> Option<String> {
        (**self).section_title(index)
    }
    fn render_page(&mut self, page: u32, width: u32) -> Result<image::Image, BookError> {
        (**self).render_page(page, width)
    }
    fn page_text(&mut self, page: u32) -> Result<Option<String>, BookError> {
        (**self).page_text(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::CountingBook;

    #[test]
    fn a_borrowed_book_reads_as_the_book() {
        let mut book = CountingBook::new(2, Default::default());
        let mut borrowed: Box<dyn BookSource + '_> = Box::new(&mut book);
        assert_eq!(borrowed.sections().len(), 2);
        assert_eq!(borrowed.load(1).unwrap().paragraphs, ["part 1"]);
    }
}
