use crate::shared::block_on_library;
use bennovel_book_files::image::Image;
use bennovel_book_files::{BookError, BookFormat, BookSource, Section, SectionMeta};
use bennovel_core::modules::books::{ImportSection, Picture, ReadService, StoredBook};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::books::SeaOrmShelfRepo;
use bennovel_infra::DatabaseConnection;
use std::path::{Path, PathBuf};

fn reader(db: DatabaseConnection) -> ReadService<SeaOrmShelfRepo> {
    ReadService::new(SeaOrmShelfRepo::new(db))
}

/// A library book's picture by key (its cover too).
pub fn library_picture(path: &Path, novel_id: i64, key: &str) -> Result<Image, BookError> {
    let found: Option<Picture> =
        block_on_library(
            path,
            |db| async move { reader(db).picture(novel_id, key).await },
        )?;
    let picture = found.ok_or_else(|| BookError::NoImage(key.to_string()))?;
    Ok(Image::sniff(picture.bytes))
}

/// A library book opened for reading (`ReadService`): chapter titles are read up
/// front, each chapter's text when the reader's window reaches it.
pub struct DbBook {
    path: PathBuf,
    book: StoredBook,
    /// The kept original of a PDF/DjVu book, for drawing its pages.
    original: Option<Box<dyn BookSource>>,
}

impl DbBook {
    /// `original` is the kept PDF/DjVu file opened as a book, when there is one.
    pub fn open(
        path: &Path,
        novel_id: i64,
        original: Option<Box<dyn BookSource>>,
    ) -> Result<(BookFormat, Self), BookError> {
        let sections = original.as_ref().map(|o| {
            let sections = o.sections().into_iter();
            sections
                .map(|s| ImportSection {
                    label: s.label,
                    number: s.number,
                    pages: s.pages,
                })
                .collect()
        });
        let book = block_on_library(path, |db| async move {
            reader(db).open(novel_id, sections).await
        })?;
        let format = book
            .format
            .clone()
            .and_then(|f| serde_json::from_value(serde_json::Value::String(f)).ok())
            .unwrap_or(BookFormat::Txt);
        let book = Self {
            path: path.to_path_buf(),
            book,
            original,
        };
        Ok((format, book))
    }
}

impl BookSource for DbBook {
    fn title(&self) -> Option<String> {
        Some(self.book.title.clone())
    }

    fn sections(&self) -> Vec<SectionMeta> {
        self.book
            .chapters
            .iter()
            .map(|c| SectionMeta {
                label: (!c.title.is_empty()).then(|| c.title.clone()),
                pages: c.pages,
                number: c.number,
            })
            .collect()
    }

    fn image(&mut self, key: &str) -> Result<Image, BookError> {
        library_picture(&self.path, self.book.novel_id, key)
    }

    fn page_images(&self) -> bool {
        self.original.as_ref().is_some_and(|o| o.page_images())
    }

    fn render_page(&mut self, page: u32, width: u32) -> Result<Image, BookError> {
        match &mut self.original {
            Some(o) => o.render_page(page, width),
            None => Err(BookError::NoImage(format!("page {page}"))),
        }
    }

    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        let chapter = self
            .book
            .chapters
            .get(index)
            .ok_or(BookError::NoSection(index))?;
        let (id, lang) = (chapter.id, self.book.lang.as_str());
        let paragraphs = block_on_library(&self.path, |db| async move {
            reader(db).chapter(id, lang).await
        })
        .map_err(|e: AppError| BookError::Parse(e.to_string()))?;
        Ok(Section { index, paragraphs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{book, ScannedBook};

    #[test]
    fn reads_a_library_book_and_its_page_ranges_from_the_original() {
        let (conn, novel) = book("db-book");
        let path = Path::new(conn.path().unwrap());
        let (format, mut db_book) = DbBook::open(path, novel, Some(Box::new(ScannedBook))).unwrap();
        assert_eq!(format, BookFormat::Txt);
        let pages: Vec<_> = db_book.sections().iter().map(|s| s.pages).collect();
        assert_eq!(pages, [Some([1, 2]), Some([3, 4])]);
        assert_eq!(db_book.load(1).unwrap().paragraphs, ["Second chapter."]);
        assert!(matches!(db_book.load(2), Err(BookError::NoSection(2))));
        assert!(db_book.image("nope.png").is_err());
        assert!(DbBook::open(path, novel + 1, None).is_err());
    }
}
