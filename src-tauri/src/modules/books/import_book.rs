use super::{BookImportSource, FsOriginalFiles};
use crate::shared::block_on_library;
use bennovel_book_files::{BookFormat, BookSource};
use bennovel_core::modules::books::{ChapterNo, ImportService, StagedOriginal};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::books::SeaOrmImportRepo;
use std::path::Path;

/// Copies an opened book file into the library at `db_file` (`ImportService`);
/// `on_progress(done, total)` follows each chapter. Returns the new book's id.
pub fn import_book(
    db_file: &Path,
    format: BookFormat,
    source: &mut dyn BookSource,
    file_name: &str,
    on_progress: impl FnMut(usize, usize) + Send,
) -> Result<i64, AppError> {
    import_file(
        db_file,
        format,
        Box::new(source),
        None,
        file_name,
        on_progress,
    )
}

/// `import_book`, the book read from `staged` (a PDF/DjVu copy, see
/// `FsOriginalFiles::stage`), kept as the book's original once imported.
pub fn import_file(
    db_file: &Path,
    format: BookFormat,
    source: Box<dyn BookSource + '_>,
    staged: Option<StagedOriginal>,
    file_name: &str,
    mut on_progress: impl FnMut(usize, usize) + Send,
) -> Result<i64, AppError> {
    let format = serde_json::to_value(format)
        .ok()
        .and_then(|v| v.as_str().map(String::from));
    let source = Box::new(BookImportSource(source));
    let files = FsOriginalFiles::new(db_file.to_path_buf());
    block_on_library(db_file, |db| async move {
        ImportService::new(SeaOrmImportRepo::new(db))
            .import_keeping(&files, source, staged, format, file_name, &mut on_progress)
            .await
    })
}

/// Adds an opened file to library book `novel_id` as one chapter, numbered `number`
/// (`ImportService::add_chapter`). Returns the chapter's id.
pub fn add_chapter_file(
    db_file: &Path,
    novel_id: i64,
    number: ChapterNo,
    title: Option<String>,
    source: Box<dyn BookSource + '_>,
) -> Result<i64, AppError> {
    let mut source = BookImportSource(source);
    block_on_library(db_file, |db| async move {
        ImportService::new(SeaOrmImportRepo::new(db))
            .add_chapter(novel_id, number, title, &mut source)
            .await
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::books::DbBook;
    use crate::testing::{book, books, BusyBook, DetailedBook, FakeSections, ScannedBook};
    use bennovel_book_files::BookError;
    use bennovel_core::modules::books::BookEdit;

    /// Chapters the import writes at a time.
    const IMPORT_BATCH: usize = 20;

    #[test]
    fn imports_into_the_library_file() {
        let (conn, _) = book("import-book");
        let path = Path::new(conn.path().unwrap());
        let mut seen = Vec::new();
        let id = import_book(
            path,
            BookFormat::Pdf,
            &mut ScannedBook,
            "sach.pdf",
            |d, t| seen.push((d, t)),
        )
        .unwrap();
        assert_eq!(seen, vec![(1, 2), (2, 2)]);
        let (format, name): (String, String) = conn
            .query_row(
                "select source_format, source_name from novels where id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((format.as_str(), name.as_str()), ("pdf", "sach.pdf"));
    }

    #[test]
    fn an_added_file_shows_as_its_numbered_chapter() {
        let path = crate::testing::temp_library("add-chapter");
        let conn = crate::testing::library_conn(&path);
        let mut whole = FakeSections(vec![(Some("Một"), vec!["1"]), (Some("Hai"), vec!["2"])]);
        let id = crate::testing::import(&conn, BookFormat::Txt, &mut whole, "a.txt");
        let file = FakeSections(vec![(None, vec!["Một chấm hai.", "\u{FFFC}a.png"])]);
        let no = ChapterNo::parse("1.2").unwrap();
        add_chapter_file(&path, id, no, Some("Ngoại truyện".into()), Box::new(file)).unwrap();
        let (_, mut book) = DbBook::open(&path, id, None).unwrap();
        let sections = book.sections();
        assert_eq!(sections.len(), 3);
        assert_eq!(sections[1].number, Some(no));
        assert_eq!(sections[1].label.as_deref(), Some("Ngoại truyện"));
        assert_eq!(book.load(1).unwrap().paragraphs[0], "Một chấm hai.");
    }

    #[test]
    fn import_leaves_the_library_writable_while_it_reads() {
        let path = crate::testing::temp_library("import-busy");
        let conn = crate::testing::library_conn(&path);
        let mut book = BusyBook::new(&path, IMPORT_BATCH * 2 + 5, None);
        let id = crate::testing::import(&conn, BookFormat::Pdf, &mut book, "a.pdf");
        let chapters: i64 = conn
            .query_row(
                "select count(*) from chapters where novel_id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(chapters, (IMPORT_BATCH * 2 + 5) as i64);
        assert_eq!(
            books(&path, |s| async move { s.list().await })[0].title,
            "Sách bận"
        );
    }

    #[test]
    fn a_failed_import_leaves_nothing() {
        let path = crate::testing::temp_library("import-fail");
        let conn = crate::testing::library_conn(&path);
        let mut book = BusyBook::new(&path, IMPORT_BATCH + 5, Some(IMPORT_BATCH + 2));
        let got = import_book(&path, BookFormat::Pdf, &mut book, "a.pdf", |_, _| {});
        assert!(got.is_err());
        assert!(books(&path, |s| async move { s.list().await }).is_empty());
        let left: i64 = conn
            .query_row(
                "select (select count(*) from novels) + (select count(*) from chapters)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn imports_reads_and_resumes() {
        let path = crate::testing::temp_library("library");
        let conn = crate::testing::library_conn(&path);
        let mut book = FakeSections(vec![
            (None, vec!["Lời nói đầu của tác giả."]),
            (
                Some("Chương 1"),
                vec!["Chương 1", "Ngày xưa có một cô bé.", "Hết chương."],
            ),
            (Some("Chương 2"), vec![]),
        ]);
        let mut seen = Vec::new();
        let id = import_book(
            &path,
            BookFormat::Epub,
            &mut book,
            "content://x/document/T%E1%BA%A5m%20C%C3%A1m.epub",
            |d, t| seen.push((d, t)),
        )
        .unwrap();
        assert_eq!(seen, vec![(1, 3), (2, 3), (3, 3)]);

        let listed = books(&path, |s| async move { s.list().await });
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "Tấm Cám");
        assert_eq!(listed[0].lang, "vi");
        assert_eq!(listed[0].format.as_deref(), Some("epub"));
        assert_eq!(listed[0].chapter_count, 3);
        assert_eq!(listed[0].last_read, None);

        let (format, mut db_book) = DbBook::open(&path, id, None).unwrap();
        assert_eq!(format, BookFormat::Epub);
        // Labels are kept as the book gives them; no number is read off them.
        let sections = db_book.sections();
        let labels: Vec<_> = sections.iter().map(|s| s.label.clone()).collect();
        let numbers: Vec<_> = sections.iter().map(|s| s.number).collect();
        assert_eq!(
            labels,
            vec![None, Some("Chương 1".into()), Some("Chương 2".into())]
        );
        assert_eq!(numbers, vec![None, None, None]);
        assert_eq!(
            db_book.load(1).unwrap().paragraphs,
            vec!["Chương 1", "Ngày xưa có một cô bé.", "Hết chương."]
        );
        assert!(db_book.load(2).unwrap().paragraphs.is_empty());
        assert!(matches!(db_book.load(3), Err(BookError::NoSection(3))));

        books(&path, |s| async move { s.save_progress(id, 1, 0.4).await });
        books(&path, |s| async move { s.save_progress(id, 2, 1.5).await });
        let last = books(&path, |s| async move { s.find(id).await })
            .last_read
            .unwrap();
        assert_eq!((last.index, last.progress), (2, 1.0));

        assert_eq!(listed[0].author, None);
        let edited = books(&path, |s| async move {
            s.update(
                id,
                BookEdit::from_input(" Tấm và Cám ", "Khuyết danh", "Truyện cổ."),
            )
            .await
        });
        assert_eq!(edited.title, "Tấm và Cám");
        assert_eq!(edited.author.as_deref(), Some("Khuyết danh"));
        assert_eq!(edited.description, "Truyện cổ.");
        let edited = books(&path, |s| async move {
            s.update(id, BookEdit::from_input("", "", "")).await
        });
        assert_eq!((edited.title.as_str(), edited.author), ("Tấm và Cám", None));
        let authors: i64 = conn
            .query_row("select count(*) from authors", [], |r| r.get(0))
            .unwrap();
        assert_eq!(authors, 1); // "Khuyết danh" went with its last book

        books(&path, |s| async move { s.delete(id).await });
        assert!(books(&path, |s| async move { s.list().await }).is_empty());
        let left: i64 = conn
            .query_row("select (select count(*) from chapters) + (select count(*) from authors) + (select count(*) from reading_history)", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn imports_a_txt_file() {
        let dir = bennovel_book_files::testing::test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("truyen-{}.txt", std::process::id()));
        let para = "Ngày xưa có một cô bé tên là Tấm, sống cùng dì ghẻ và Cám.\n";
        std::fs::write(&file, para.repeat(3000)).unwrap(); // ~190 KB: several sections
        let ctx = bennovel_book_files::OpenCtx {
            name: file.display().to_string(),
            path: Some(file.clone()),
            cache_dir: dir.clone(),
            pdfium_dirs: vec![],
        };
        let (format, mut source) =
            bennovel_book_files::open_source(std::fs::File::open(&file).unwrap(), &ctx).unwrap();
        let sections = source.sections().len();
        assert!(sections > 1);

        let path = crate::testing::temp_library("txt");
        let conn = crate::testing::library_conn(&path);
        let id = crate::testing::import(&conn, format, source.as_mut(), &ctx.name);
        let book = books(&path, |s| async move { s.find(id).await });
        assert_eq!(
            (book.lang.as_str(), book.chapter_count),
            ("vi", sections as i64)
        );
        assert!(book.title.starts_with("truyen-"));

        let (_, mut db_book) = DbBook::open(&path, id, None).unwrap();
        assert_eq!(
            db_book.load(0).unwrap().paragraphs,
            source.load(0).unwrap().paragraphs
        );
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn imports_author_and_description() {
        let path = crate::testing::temp_library("details");
        let conn = crate::testing::library_conn(&path);
        let mut book = DetailedBook(FakeSections(vec![(
            None,
            vec!["Trăm năm trong cõi người ta"],
        )]));
        let a = crate::testing::import(&conn, BookFormat::Epub, &mut book, "a.epub");
        let b = crate::testing::import(&conn, BookFormat::Epub, &mut book, "b.epub");
        let got = books(&path, |s| async move { s.find(a).await });
        assert_eq!(got.author.as_deref(), Some("Nguyễn Du"));
        assert_eq!(got.description, "Truyện thơ.");
        assert!(got.has_cover);
        let cover = crate::modules::books::library_picture(
            &path,
            a,
            bennovel_core::modules::books::COVER_KEY,
        );
        assert_eq!(cover.unwrap().bytes, b"\x89PNG bia");
        // The cover is not a picture of the text.
        let (_, mut db_book) = DbBook::open(&path, a, None).unwrap();
        assert_eq!(
            db_book.load(0).unwrap().paragraphs,
            ["Trăm năm trong cõi người ta"]
        );
        // The second book shares the author row.
        let authors: i64 = conn
            .query_row(
                "select count(distinct author_id) from novels where id in (?1, ?2)",
                [a, b],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(authors, 1);
    }

    #[test]
    fn imports_pictures_into_the_database() {
        let path = crate::testing::temp_library("pictures");
        let conn = crate::testing::library_conn(&path);
        let mut book = FakeSections(vec![
            (None, vec!["Mở đầu", "\u{FFFC}a.png", "\u{FFFC}missing.png"]),
            (None, vec!["\u{FFFC}a.png", "Hết"]),
        ]);
        let id = crate::testing::import(&conn, BookFormat::Epub, &mut book, "a.epub");
        let (_, mut db_book) = DbBook::open(&path, id, None).unwrap();
        assert_eq!(db_book.load(0).unwrap().paragraphs[1], "\u{FFFC}a.png");
        assert_eq!(db_book.image("a.png").unwrap().mime, "image/png");
        assert!(db_book.image("missing.png").is_err());
        assert!(!db_book.page_images());
        books(&path, |s| async move { s.delete(id).await });
        let left: i64 = conn
            .query_row("select count(*) from chapter_images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }
}
