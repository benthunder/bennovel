use crate::modules::books::{ChapterNo, ImportChapter, ImportRepo, NewBook};
use crate::shared::AppError;
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Default, Clone)]
struct Imported {
    book: Option<NewBook>,
    batches: Vec<Vec<ImportChapter>>,
    listed: bool,
}

/// In-memory `ImportRepo`: the books started, their chapter batches, and which are in
/// the library.
#[derive(Default)]
pub struct FakeImportRepo {
    books: Mutex<BTreeMap<i64, Imported>>,
}

impl FakeImportRepo {
    fn with<T>(&self, novel_id: i64, f: impl FnOnce(&Imported) -> T) -> T {
        f(self.books.lock().unwrap().get(&novel_id).expect("book"))
    }

    pub fn book(&self, novel_id: i64) -> Option<NewBook> {
        self.with(novel_id, |b| b.book.clone())
    }

    /// The size of each batch of chapters written.
    pub fn batches(&self, novel_id: i64) -> Vec<usize> {
        self.with(novel_id, |b| b.batches.iter().map(Vec::len).collect())
    }

    pub fn chapters(&self, novel_id: i64) -> Vec<ImportChapter> {
        self.with(novel_id, |b| b.batches.concat())
    }

    /// The book's title row is written.
    pub fn listed(&self, novel_id: i64) -> bool {
        self.with(novel_id, |b| b.listed)
    }

    pub fn is_empty(&self) -> bool {
        self.books.lock().unwrap().is_empty()
    }
}

impl ImportRepo for FakeImportRepo {
    async fn start(&self, book: &NewBook) -> Result<i64, AppError> {
        let mut books = self.books.lock().unwrap();
        let id = books.keys().last().copied().unwrap_or(0) + 1;
        let row = Imported {
            book: Some(book.clone()),
            ..Default::default()
        };
        books.insert(id, row);
        Ok(id)
    }

    async fn add_chapters(
        &self,
        novel_id: i64,
        _lang: &str,
        chapters: &[ImportChapter],
    ) -> Result<(), AppError> {
        let mut books = self.books.lock().unwrap();
        let book = books.get_mut(&novel_id).expect("book");
        book.batches.push(chapters.to_vec());
        Ok(())
    }

    async fn book_lang(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        let books = self.books.lock().unwrap();
        Ok(books
            .get(&novel_id)
            .and_then(|b| b.book.as_ref())
            .map(|b| b.lang.clone()))
    }

    async fn chapter_numbers(&self, novel_id: i64) -> Result<Vec<Option<ChapterNo>>, AppError> {
        Ok(self.chapters(novel_id).iter().map(|c| c.number).collect())
    }

    async fn insert_chapter(
        &self,
        novel_id: i64,
        _lang: &str,
        chapter: &ImportChapter,
    ) -> Result<i64, AppError> {
        let mut books = self.books.lock().unwrap();
        let book = books.get_mut(&novel_id).expect("book");
        let mut all = book.batches.concat();
        all.insert(chapter.index.min(all.len()), chapter.clone());
        for (i, c) in all.iter_mut().enumerate() {
            c.index = i;
        }
        book.batches = vec![all];
        Ok(chapter.index as i64 + 1)
    }

    async fn finish(
        &self,
        novel_id: i64,
        _lang: &str,
        _title: &str,
        _description: &str,
    ) -> Result<(), AppError> {
        let mut books = self.books.lock().unwrap();
        books.get_mut(&novel_id).expect("book").listed = true;
        Ok(())
    }

    async fn discard(&self, novel_id: i64) -> Result<(), AppError> {
        self.books.lock().unwrap().remove(&novel_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn gives_each_book_a_new_id() {
        let repo = FakeImportRepo::default();
        let book = NewBook {
            title: "T".into(),
            author: None,
            lang: "vi".into(),
            chapters: 0,
            format: None,
            file_name: "t".into(),
            cover: None,
        };
        assert_eq!(repo.start(&book).await.unwrap(), 1);
        assert_eq!(repo.start(&book).await.unwrap(), 2);
    }
}
