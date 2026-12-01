use super::{ImportChapter, ImportRepo, ImportSource, NewBook, OriginalFiles, StagedOriginal};
use crate::shared::{detect_lang, file_stem, image_key, word_count, AppError};
use std::collections::HashSet;

/// Chapters read before each write of an import.
const BATCH: usize = 20;
const BATCH_BYTES: usize = 8 * 1024 * 1024;
/// Text of the first chapters the language is told from.
const SAMPLE: usize = 20_000;
const SAMPLE_CHAPTERS: usize = 3;

/// Copies book files into the library, one section at a time, so a file is never
/// held in memory whole.
pub struct ImportService<R: ImportRepo> {
    repo: R,
}

impl<R: ImportRepo> ImportService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// Imports `source` (a file of `format`, named `file_name`); `on_progress(done,
    /// total)` follows each chapter. Returns the new book's id.
    ///
    /// Reading a book (a PDF above all) is slow and the translation queues write to
    /// the same file meanwhile, so chapters are read a batch at a time outside any
    /// write and each batch is written in a short one. The book stays out of the
    /// library until every chapter is in; a failed import removes what it wrote.
    pub async fn import(
        &self,
        source: &mut dyn ImportSource,
        format: Option<String>,
        file_name: &str,
        on_progress: &mut (dyn FnMut(usize, usize) + Send),
    ) -> Result<i64, AppError> {
        let total = source.sections().len();
        // The language is decided from the first chapters before anything is written.
        let mut first = Vec::new();
        let mut sample = String::new();
        for i in 0..total.min(SAMPLE_CHAPTERS) {
            let paragraphs = source.load(i)?;
            for p in &paragraphs {
                if sample.len() < SAMPLE {
                    sample.push_str(p);
                    sample.push('\n');
                }
            }
            first.push(paragraphs);
        }
        let lang = detect_lang(&sample).to_string();
        let title = source
            .title()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| file_stem(file_name));
        let book = NewBook {
            title: title.clone(),
            author: source.author().filter(|a| !a.trim().is_empty()),
            lang: lang.clone(),
            chapters: total,
            format,
            file_name: file_name.into(),
            cover: source.cover(),
        };
        let description = source.description().unwrap_or_default();
        let novel_id = self.repo.start(&book).await?;
        let copied = self.copy(novel_id, &lang, source, first, on_progress).await;
        let done = match copied {
            Ok(()) => {
                self.repo
                    .finish(novel_id, &lang, &title, &description)
                    .await
            }
            Err(e) => Err(e),
        };
        if let Err(e) = done {
            let _ = self.repo.discard(novel_id).await;
            return Err(e);
        }
        if total > 0 {
            on_progress(total, total);
        }
        Ok(novel_id)
    }

    /// `import`, then `staged` (the copy `source` reads) becomes the book's original;
    /// a failed import drops it.
    pub async fn import_keeping(
        &self,
        files: &impl OriginalFiles,
        mut source: Box<dyn ImportSource + '_>,
        staged: Option<StagedOriginal>,
        format: Option<String>,
        file_name: &str,
        on_progress: &mut (dyn FnMut(usize, usize) + Send),
    ) -> Result<i64, AppError> {
        let imported = self
            .import(source.as_mut(), format, file_name, on_progress)
            .await;
        // why: the copy is open through `source`; it moves only once closed (Windows).
        drop(source);
        let Some(staged) = staged else {
            return imported;
        };
        match imported {
            Ok(novel_id) => files.keep(&staged, novel_id).map(|_| novel_id),
            Err(e) => {
                files.discard(&staged);
                Err(e)
            }
        }
    }

    /// The chapters, in batches; `first` are those already read.
    async fn copy(
        &self,
        novel_id: i64,
        lang: &str,
        source: &mut dyn ImportSource,
        first: Vec<Vec<String>>,
        on_progress: &mut (dyn FnMut(usize, usize) + Send),
    ) -> Result<(), AppError> {
        let sections = source.sections();
        let total = sections.len();
        let mut first = first.into_iter();
        let mut stored = HashSet::new();
        let mut batch = Vec::new();
        let mut bytes = 0;
        for (index, meta) in sections.into_iter().enumerate() {
            let paragraphs = match first.next() {
                Some(p) => p,
                None => source.load(index)?,
            };
            // Pictures are copied in as they are met; one the book can't produce is
            // skipped (the reader hides a missing one).
            let mut pictures = Vec::new();
            for key in paragraphs.iter().filter_map(|p| image_key(p)) {
                if stored.insert(key.to_string()) {
                    if let Some(picture) = source.picture(key) {
                        bytes += picture.bytes.len();
                        pictures.push((key.to_string(), picture));
                    }
                }
            }
            let words = paragraphs
                .iter()
                .filter(|p| image_key(p).is_none())
                .map(|p| word_count(p))
                .sum();
            // Titles and numbers are stored as the book gives them; nothing is guessed
            // from the text.
            let title = meta.label.or_else(|| source.section_title(index));
            bytes += paragraphs.iter().map(String::len).sum::<usize>();
            batch.push(ImportChapter {
                index,
                number: meta.number,
                pages: meta.pages,
                title: title.unwrap_or_default(),
                words,
                paragraphs,
                pictures,
            });
            if batch.len() >= BATCH || bytes >= BATCH_BYTES {
                self.repo.add_chapters(novel_id, lang, &batch).await?;
                batch.clear();
                bytes = 0;
            }
            // The last chapter is reported once the book is in the library.
            if index + 1 < total {
                on_progress(index + 1, total);
            }
        }
        if !batch.is_empty() {
            self.repo.add_chapters(novel_id, lang, &batch).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeImportRepo, FakeImportSource, FakeOriginalFiles};

    #[tokio::test]
    async fn imports_chapters_in_batches_and_reports_each() {
        let repo = FakeImportRepo::default();
        let service = ImportService::new(repo);
        let chapters: Vec<(Option<&str>, &[&str])> = (0..BATCH + 5)
            .map(|_| (Some("Chương"), &["Một đoạn văn."][..]))
            .collect();
        let mut source = FakeImportSource::new(&chapters);
        let mut seen = Vec::new();
        let name = "content://x/document/T%E1%BA%A5m%20C%C3%A1m.epub";
        let id = service
            .import(&mut source, Some("epub".into()), name, &mut |d, t| {
                seen.push((d, t))
            })
            .await
            .unwrap();
        let book = service.repo.book(id).unwrap();
        assert_eq!((book.title.as_str(), book.lang.as_str()), ("Tấm Cám", "vi"));
        assert_eq!(service.repo.batches(id), vec![BATCH, 5]);
        assert!(service.repo.listed(id));
        assert_eq!(seen.len(), BATCH + 5);
        assert_eq!(seen.last(), Some(&(BATCH + 5, BATCH + 5)));
    }

    #[tokio::test]
    async fn a_failed_import_leaves_nothing() {
        let service = ImportService::new(FakeImportRepo::default());
        let chapters: Vec<(Option<&str>, &[&str])> =
            (0..BATCH + 5).map(|_| (None, &["Đoạn."][..])).collect();
        let mut source = FakeImportSource::new(&chapters).failing_at(BATCH + 2);
        let got = service
            .import(&mut source, None, "a.pdf", &mut |_, _| {})
            .await;
        assert!(got.is_err());
        assert!(service.repo.is_empty());
    }

    #[tokio::test]
    async fn stores_each_picture_once_and_counts_only_words() {
        let service = ImportService::new(FakeImportRepo::default());
        let mut source = FakeImportSource::new(&[
            (None, &["Mở đầu", "\u{FFFC}a.png", "\u{FFFC}missing.png"]),
            (Some("Hai"), &["\u{FFFC}a.png", "Hết"]),
        ])
        .with_picture("a.png");
        let id = service
            .import(&mut source, None, "a.epub", &mut |_, _| {})
            .await
            .unwrap();
        let chapters = service.repo.chapters(id);
        assert_eq!(chapters[0].pictures.len(), 1);
        assert!(chapters[1].pictures.is_empty());
        assert_eq!((chapters[0].words, chapters[1].title.as_str()), (2, "Hai"));
    }

    fn staged() -> Option<StagedOriginal> {
        Some(StagedOriginal {
            path: "importing-1.pdf".into(),
            ext: "pdf".into(),
        })
    }

    #[tokio::test]
    async fn keeps_the_staged_copy_as_the_new_books_original() {
        let service = ImportService::new(FakeImportRepo::default());
        let files = FakeOriginalFiles::default();
        let source = Box::new(FakeImportSource::new(&[(None, &["Một."])]));
        let id = service
            .import_keeping(&files, source, staged(), None, "a.pdf", &mut |_, _| {})
            .await
            .unwrap();
        assert_eq!(files.kept(), vec![("importing-1.pdf".to_string(), id)]);
        assert!(files.discarded().is_empty());
    }

    #[tokio::test]
    async fn a_failed_import_drops_the_staged_copy() {
        let service = ImportService::new(FakeImportRepo::default());
        let files = FakeOriginalFiles::default();
        let source =
            Box::new(FakeImportSource::new(&[(None, &["a"]), (None, &["b"])]).failing_at(1));
        let got = service
            .import_keeping(&files, source, staged(), None, "a.pdf", &mut |_, _| {})
            .await;
        assert!(got.is_err());
        assert_eq!(files.discarded(), vec!["importing-1.pdf".to_string()]);
        assert!(files.kept().is_empty());
    }
}
