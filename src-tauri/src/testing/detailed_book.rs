use super::FakeSections;
use bennovel_book_files::{image::Image, BookError, BookSource, Section, SectionMeta};

/// A one-section book with a title, author, description and cover.
pub struct DetailedBook(pub FakeSections);

impl BookSource for DetailedBook {
    fn title(&self) -> Option<String> {
        Some("Sách có tác giả".into())
    }
    fn author(&self) -> Option<String> {
        Some("Nguyễn Du".into())
    }
    fn description(&self) -> Option<String> {
        Some("Truyện thơ.".into())
    }
    fn cover(&mut self) -> Option<Image> {
        Some(Image::sniff(b"\x89PNG bia".to_vec()))
    }
    fn sections(&self) -> Vec<SectionMeta> {
        self.0.sections()
    }
    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        self.0.load(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_its_details_and_cover() {
        let mut book = DetailedBook(FakeSections(vec![(None, vec!["x"])]));
        assert_eq!(book.author().as_deref(), Some("Nguyễn Du"));
        assert!(book.cover().is_some());
    }
}
