use super::FakeSections;
use bennovel_book_files::{image::Image, BookError, BookSource, Section, SectionMeta};
use rusqlite::Connection;
use std::path::Path;

/// A book whose reading writes to the library from another connection that won't
/// wait (a translation thread saving a chapter meanwhile), and can fail at a section.
pub struct BusyBook {
    book: FakeSections,
    other: Connection,
    fail_at: Option<usize>,
}

impl BusyBook {
    /// `sections` one-paragraph chapters on the library at `path`.
    pub fn new(path: &Path, sections: usize, fail_at: Option<usize>) -> Self {
        let other = super::library_conn(path);
        other.busy_timeout(std::time::Duration::ZERO).unwrap();
        let book = FakeSections(
            (0..sections)
                .map(|_| (Some("Chương"), vec!["Một đoạn văn."]))
                .collect(),
        );
        Self {
            book,
            other,
            fail_at,
        }
    }
}

impl BookSource for BusyBook {
    fn title(&self) -> Option<String> {
        Some("Sách bận".into())
    }
    fn author(&self) -> Option<String> {
        Some("Tác giả".into())
    }
    fn sections(&self) -> Vec<SectionMeta> {
        self.book.sections()
    }
    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        if self.fail_at == Some(index) {
            return Err(BookError::Parse("hỏng".into()));
        }
        self.other
            .execute(
                "insert into authors (slug, name) values (?1, ?1)",
                [format!("khac-{index}")],
            )
            .map_err(|e| BookError::Parse(e.to_string()))?;
        self.book.load(index)
    }
    fn image(&mut self, key: &str) -> Result<Image, BookError> {
        self.book.image(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fails_at_its_section() {
        let path = super::super::temp_library("busy-book");
        let mut book = BusyBook::new(&path, 2, Some(1));
        assert!(book.load(0).is_ok());
        assert!(book.load(1).is_err());
    }
}
