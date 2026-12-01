use crate::modules::books::{FolderBook, Opener};
use bennovel_book_files::image::Image;
use bennovel_book_files::{BookError, BookFormat, BookSource, Section, SectionMeta};

/// A chapter file of two one-paragraph sections, with picture `a.png`.
pub struct FakeFileBook(pub [&'static str; 2]);

impl BookSource for FakeFileBook {
    fn title(&self) -> Option<String> {
        None
    }

    fn sections(&self) -> Vec<SectionMeta> {
        let meta = || SectionMeta {
            label: None,
            pages: None,
            number: None,
        };
        vec![meta(), meta()]
    }

    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        let text = self.0.get(index).ok_or(BookError::NoSection(index))?;
        Ok(Section {
            index,
            paragraphs: vec![text.to_string()],
        })
    }

    fn image(&mut self, key: &str) -> Result<Image, BookError> {
        match key {
            "a.png" => Ok(Image::sniff(b"\x89PNG".to_vec())),
            _ => Err(BookError::NoImage(key.into())),
        }
    }
}

/// A folder book "Truyện" of the files `names`, file `i` holding `texts[i]`.
pub fn fake_folder(names: &[&str], texts: Vec<[&'static str; 2]>) -> (BookFormat, FolderBook) {
    let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    let open: Opener = Box::new(move |i| {
        Ok((
            BookFormat::Txt,
            Box::new(FakeFileBook(texts[i])) as Box<dyn BookSource>,
        ))
    });
    FolderBook::new("Truyện".into(), &names, open).unwrap()
}
