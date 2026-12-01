use crate::modules::books::{ImportSection, Picture};
use crate::shared::AppError;

/// Outbound port: a book file read section by section.
// why: sync, as the book readers (Pdfium, archives) are blocking.
pub trait ImportSource: Send {
    fn title(&self) -> Option<String>;
    fn author(&self) -> Option<String>;
    fn description(&self) -> Option<String>;
    fn cover(&mut self) -> Option<Picture>;
    fn sections(&self) -> Vec<ImportSection>;
    /// Section `index`'s paragraphs (a picture is `image_paragraph(key)`).
    fn load(&mut self, index: usize) -> Result<Vec<String>, AppError>;
    /// A chapter title found while loading section `index`.
    fn section_title(&self, index: usize) -> Option<String>;
    /// The picture named by an image paragraph.
    fn picture(&mut self, key: &str) -> Option<Picture>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeImportSource;

    #[test]
    fn the_shared_fake_implements_the_port() {
        let mut s = FakeImportSource::new(&[(Some("C1"), &["A."])]);
        assert_eq!(s.sections().len(), 1);
        assert_eq!(s.load(0).unwrap(), ["A."]);
    }
}
