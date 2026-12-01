use crate::modules::books::{BookEdit, BooksRepo, LastRead, LibraryBook};
use crate::shared::AppError;
use std::sync::Mutex;

/// In-memory `BooksRepo`, in insertion order; records `save_progress` calls.
#[derive(Default)]
pub struct FakeBooksRepo {
    books: Mutex<Vec<LibraryBook>>,
    progress: Mutex<Vec<(i64, i64, f64)>>,
}

impl FakeBooksRepo {
    pub fn with_book(self, novel_id: i64, title: &str) -> Self {
        self.books.lock().unwrap().push(LibraryBook {
            novel_id,
            title: title.into(),
            author: None,
            description: String::new(),
            lang: "vi".into(),
            format: None,
            source_name: None,
            chapter_count: 0,
            created_at: String::new(),
            has_cover: false,
            last_read: None,
        });
        self
    }

    /// (novel_id, number, progress) of each `save_progress`.
    pub fn progress_calls(&self) -> Vec<(i64, i64, f64)> {
        self.progress.lock().unwrap().clone()
    }

    fn edit(&self, novel_id: i64, f: impl FnOnce(&mut LibraryBook)) {
        if let Some(b) = self
            .books
            .lock()
            .unwrap()
            .iter_mut()
            .find(|b| b.novel_id == novel_id)
        {
            f(b);
        }
    }
}

impl BooksRepo for FakeBooksRepo {
    async fn list(&self) -> Result<Vec<LibraryBook>, AppError> {
        Ok(self.books.lock().unwrap().clone())
    }

    async fn get(&self, novel_id: i64) -> Result<Option<LibraryBook>, AppError> {
        let books = self.books.lock().unwrap();
        Ok(books.iter().find(|b| b.novel_id == novel_id).cloned())
    }

    async fn save_progress(
        &self,
        novel_id: i64,
        number: i64,
        progress: f64,
        at: &str,
    ) -> Result<(), AppError> {
        self.progress
            .lock()
            .unwrap()
            .push((novel_id, number, progress));
        self.edit(novel_id, |b| {
            b.last_read = Some(LastRead {
                index: (number - 1).max(0) as usize,
                progress,
                last_read_at: at.into(),
            })
        });
        Ok(())
    }

    async fn update_details(
        &self,
        novel_id: i64,
        edit: &BookEdit,
        _at: &str,
    ) -> Result<(), AppError> {
        self.edit(novel_id, |b| {
            if let Some(title) = &edit.title {
                b.title = title.clone();
            }
            b.author = edit.author.clone();
            b.description = edit.description.clone();
        });
        Ok(())
    }

    async fn delete(&self, novel_id: i64, _deleted_at: i64) -> Result<(), AppError> {
        self.books
            .lock()
            .unwrap()
            .retain(|b| b.novel_id != novel_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lists_and_removes_books() {
        let repo = FakeBooksRepo::default().with_book(1, "A").with_book(2, "B");
        repo.delete(1, 0).await.unwrap();
        let ids: Vec<i64> = repo
            .list()
            .await
            .unwrap()
            .iter()
            .map(|b| b.novel_id)
            .collect();
        assert_eq!(ids, vec![2]);
    }
}
