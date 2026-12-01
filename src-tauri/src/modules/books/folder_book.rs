//! A folder of chapter files imported as one book: every file becomes one chapter,
//! in the order of the file paths (subfolders and names compared with their digit
//! runs as numbers, so "Chương 2" comes before "Chương 10"). Nothing is guessed from
//! the text: the chapter number is the file's place in that order and its title is
//! the file name.

use bennovel_book_files::image::{self, Image};
use bennovel_book_files::{BookError, BookFormat, BookSource, Section, SectionMeta};
use bennovel_core::modules::books::{chapter_title, ChapterNo};
use bennovel_core::shared::{file_stem, natural_cmp, percent_decode};

/// Opens file `i` (in the order given to `FolderBook::new`) as a book.
pub type Opener =
    Box<dyn FnMut(usize) -> Result<(BookFormat, Box<dyn BookSource>), BookError> + Send>;

/// One chapter file.
struct Chapter {
    /// Index for the opener.
    file: usize,
    /// The folder part of the file's path: subfolders are read in order
    /// ("Quyển 1/…" before "Quyển 2/…"), files right in the folder first.
    dir: String,
    /// File name without extension: the chapter title, and the order in its folder.
    name: String,
}

/// A folder of chapter files read as one book. Only the file being read is open.
pub struct FolderBook {
    title: String,
    chapters: Vec<Chapter>,
    open: Opener,
    /// The file opened last, by chapter index; pictures are read from it.
    current: Option<(usize, Box<dyn BookSource>)>,
}

impl FolderBook {
    /// `names` are the files' paths or URIs, `title` the book title (the folder name).
    /// Returns the format of the first chapter with the book.
    pub fn new(
        title: String,
        names: &[String],
        mut open: Opener,
    ) -> Result<(BookFormat, Self), BookError> {
        if names.is_empty() {
            return Err(BookError::Parse("no book files in this folder".into()));
        }
        let mut chapters: Vec<Chapter> = names
            .iter()
            .enumerate()
            .map(|(file, name)| {
                // Android document URIs carry the path encoded ("primary%3ANovels%2FC1.txt").
                let path = percent_decode(name);
                let dir = match path.rsplit_once(['/', '\\']) {
                    Some((dir, _)) => dir.to_string(),
                    None => String::new(),
                };
                Chapter {
                    file,
                    dir,
                    name: file_stem(name),
                }
            })
            .collect();
        chapters.sort_by(|a, b| {
            natural_cmp(&a.dir, &b.dir)
                .then_with(|| natural_cmp(&a.name, &b.name))
                .then(a.file.cmp(&b.file))
        });
        let (format, first) = open(chapters[0].file)?;
        Ok((
            format,
            Self {
                title,
                chapters,
                open,
                current: Some((0, first)),
            },
        ))
    }

    fn source(&mut self, index: usize) -> Result<&mut Box<dyn BookSource>, BookError> {
        if self.current.as_ref().map(|(i, _)| *i) != Some(index) {
            let file = self
                .chapters
                .get(index)
                .ok_or(BookError::NoSection(index))?
                .file;
            self.current = None; // close the previous file first
            let (_, source) = (self.open)(file)?;
            self.current = Some((index, source));
        }
        Ok(&mut self.current.as_mut().unwrap().1)
    }
}

impl BookSource for FolderBook {
    fn title(&self) -> Option<String> {
        Some(self.title.clone())
    }

    fn sections(&self) -> Vec<SectionMeta> {
        self.chapters
            .iter()
            .enumerate()
            .map(|(i, c)| SectionMeta {
                label: chapter_title(&c.name),
                pages: None,
                number: Some(ChapterNo::new(i as i64 + 1, 0)),
            })
            .collect()
    }

    /// The whole file as one chapter; picture keys get the chapter's index in front
    /// (`3/cover.jpg`), so files using the same picture names don't clash.
    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        let source = self.source(index)?;
        let mut paragraphs = Vec::new();
        for i in 0..source.sections().len() {
            for p in source.load(i)?.paragraphs {
                match image::key_of(&p) {
                    Some(key) => paragraphs.push(format!("{}{index}/{key}", image::IMAGE_MARK)),
                    None => paragraphs.push(p),
                }
            }
        }
        Ok(Section { index, paragraphs })
    }

    fn section_title(&self, index: usize) -> Option<String> {
        chapter_title(&self.chapters.get(index)?.name)
    }

    fn image(&mut self, key: &str) -> Result<Image, BookError> {
        let (index, key) = key
            .split_once('/')
            .and_then(|(i, k)| Some((i.parse::<usize>().ok()?, k)))
            .ok_or_else(|| BookError::NoImage(key.to_string()))?;
        self.source(index)?.image(key)
    }
}

#[cfg(test)]
mod tests {
    use super::super::walk_book_files;
    use crate::testing::fake_folder;
    use bennovel_core::modules::books::ChapterNo;

    #[test]
    fn orders_files_by_name_without_reading_them() {
        let (_, mut book) = fake_folder(
            &[
                "content://x/document/primary%3AT%2FCh%C6%B0%C6%A1ng%2010.txt",
                "content://x/document/primary%3AT%2FL%E1%BB%9Di%20b%E1%BA%A1t.txt",
                "content://x/document/primary%3AT%2FCh%C6%B0%C6%A1ng%202.txt",
                "content://x/document/primary%3AT%2FCh%C6%B0%C6%A1ng%201.txt",
            ],
            vec![
                // The text says otherwise; the file names decide.
                ["Chương 99: Mười", "hết"],
                ["Bạt", "hết"],
                ["Hai", "\u{FFFC}a.png"],
                ["Một", "hết"],
            ],
        );
        use bennovel_book_files::BookSource;
        let sections = book.sections();
        let numbers: Vec<_> = sections.iter().map(|s| s.number).collect();
        assert_eq!(numbers, [1, 2, 3, 4].map(|n| Some(ChapterNo::new(n, 0))));
        let labels: Vec<_> = sections.iter().map(|s| s.label.clone().unwrap()).collect();
        assert_eq!(labels, ["Chương 1", "Chương 2", "Chương 10", "Lời bạt"]);
        assert_eq!(book.load(0).unwrap().paragraphs, ["Một", "hết"]);
        assert_eq!(book.section_title(2).as_deref(), Some("Chương 10"));
        assert_eq!(book.load(1).unwrap().paragraphs, ["Hai", "\u{FFFC}1/a.png"]);
        assert_eq!(book.image("1/a.png").unwrap().mime, "image/png");
        assert!(book.image("a.png").is_err());
        assert!(book.load(5).is_err());
    }

    #[test]
    fn imports_a_folder_as_one_book() {
        use bennovel_book_files::BookSource;
        let (format, mut book) = fake_folder(
            &["/t/Chương 2.txt", "/t/Chương 1.txt"],
            vec![
                ["Hai", "\u{FFFC}a.png"],
                ["Ngày xưa có một cô bé.", "Hết chương."],
            ],
        );
        let dir = bennovel_book_files::testing::test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("folder-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let conn = crate::testing::library_conn(&path);
        let id = crate::testing::import(&conn, format, &mut book, "Truyện");
        let saved = crate::testing::books(&path, |s| async move { s.find(id).await });
        assert_eq!(
            (
                saved.title.as_str(),
                saved.chapter_count,
                saved.lang.as_str()
            ),
            ("Truyện", 2, "vi")
        );
        let (_, mut db_book) = crate::modules::books::DbBook::open(&path, id, None).unwrap();
        let sections = db_book.sections();
        assert_eq!(
            sections.iter().map(|s| s.number).collect::<Vec<_>>(),
            [1, 2].map(|n| Some(ChapterNo::new(n, 0)))
        );
        // Titles are the file names, never guessed from the text.
        assert_eq!(sections[0].label.as_deref(), Some("Chương 1"));
        assert_eq!(sections[1].label.as_deref(), Some("Chương 2"));
        assert_eq!(
            db_book.load(0).unwrap().paragraphs,
            ["Ngày xưa có một cô bé.", "Hết chương."]
        );
        assert_eq!(db_book.image("1/a.png").unwrap().mime, "image/png");
    }

    #[test]
    fn reads_subfolders_in_order() {
        let root = bennovel_book_files::testing::test_dir()
            .join(format!("folder-order-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for f in [
            "Quyển 10/Chương 1.txt",
            "Quyển 2/Chương 2.txt",
            "Quyển 2/Chương 1.txt",
            "Mở đầu.txt",
        ] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let mut found = Vec::new();
        walk_book_files(&root, &mut found).unwrap();
        let names: Vec<String> = found.iter().map(|p| p.display().to_string()).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (_, book) = fake_folder(&refs, vec![["x", "y"]; 4]);
        let order: Vec<String> = book
            .chapters
            .iter()
            .map(|c| {
                names[c.file]
                    .strip_prefix(&root.display().to_string())
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(
            order,
            [
                "/Mở đầu.txt",
                "/Quyển 2/Chương 1.txt",
                "/Quyển 2/Chương 2.txt",
                "/Quyển 10/Chương 1.txt"
            ]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
