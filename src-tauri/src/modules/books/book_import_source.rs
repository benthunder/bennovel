use bennovel_book_files::{image::Image, BookSource};
use bennovel_core::modules::books::{ImportSection, ImportSource, Picture};
use bennovel_core::shared::AppError;

/// `ImportSource` over an opened book file.
pub struct BookImportSource<'a>(pub Box<dyn BookSource + 'a>);

fn picture(img: Image) -> Picture {
    Picture {
        mime: img.mime.into(),
        bytes: img.bytes,
    }
}

impl ImportSource for BookImportSource<'_> {
    fn title(&self) -> Option<String> {
        self.0.title()
    }

    fn author(&self) -> Option<String> {
        self.0.author()
    }

    fn description(&self) -> Option<String> {
        self.0.description()
    }

    fn cover(&mut self) -> Option<Picture> {
        self.0.cover().map(picture)
    }

    fn sections(&self) -> Vec<ImportSection> {
        let sections = self.0.sections().into_iter();
        sections
            .map(|s| ImportSection {
                label: s.label,
                number: s.number,
                pages: s.pages,
            })
            .collect()
    }

    fn load(&mut self, index: usize) -> Result<Vec<String>, AppError> {
        let section = self.0.load(index);
        let section = section.map_err(|e| AppError::Other(e.to_string()))?;
        Ok(section.paragraphs)
    }

    fn section_title(&self, index: usize) -> Option<String> {
        self.0.section_title(index)
    }

    fn picture(&mut self, key: &str) -> Option<Picture> {
        self.0.image(key).ok().map(picture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::ScannedBook;

    #[test]
    fn reads_the_books_sections_and_pages() {
        let mut book = ScannedBook;
        let mut source = BookImportSource(Box::new(&mut book));
        let sections = source.sections();
        assert_eq!(sections[1].pages, Some([3, 4]));
        assert!(source.load(0).unwrap().is_empty());
        assert!(source.picture("x").is_none());
    }
}
