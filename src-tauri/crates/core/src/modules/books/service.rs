use super::{BookEdit, BooksRepo, LibraryBook, OriginalFiles};
use crate::shared::{now_iso, now_ms, AppError};

/// Use cases of the library; knows nothing about Tauri, SQL or the file system.
pub struct BooksService<R: BooksRepo, F: OriginalFiles> {
    repo: R,
    files: F,
}

impl<R: BooksRepo, F: OriginalFiles> BooksService<R, F> {
    pub fn new(repo: R, files: F) -> Self {
        Self { repo, files }
    }

    pub async fn list(&self) -> Result<Vec<LibraryBook>, AppError> {
        self.repo.list().await
    }

    pub async fn get(&self, novel_id: i64) -> Result<Option<LibraryBook>, AppError> {
        self.repo.get(novel_id).await
    }

    /// The book, or an error when it isn't in the library.
    pub async fn find(&self, novel_id: i64) -> Result<LibraryBook, AppError> {
        self.get(novel_id)
            .await?
            .ok_or_else(|| AppError::Invalid("book not found".into()))
    }

    /// Records where the reader is: section `index` (0-based), scrolled `progress` into it.
    pub async fn save_progress(
        &self,
        novel_id: i64,
        index: usize,
        progress: f64,
    ) -> Result<(), AppError> {
        let number = index as i64 + 1;
        let progress = progress.clamp(0.0, 1.0);
        self.repo
            .save_progress(novel_id, number, progress, &now_iso())
            .await
    }

    /// Saves title, author and description; returns the book as listed.
    pub async fn update(&self, novel_id: i64, edit: BookEdit) -> Result<LibraryBook, AppError> {
        self.repo
            .update_details(novel_id, &edit, &now_iso())
            .await?;
        self.find(novel_id).await
    }

    /// Removes the book and its kept original file.
    pub async fn delete(&self, novel_id: i64) -> Result<(), AppError> {
        self.repo.delete(novel_id, now_ms()).await?;
        self.files.remove(novel_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeBooksRepo, FakeOriginalFiles};

    fn service() -> BooksService<FakeBooksRepo, FakeOriginalFiles> {
        BooksService::new(
            FakeBooksRepo::default()
                .with_book(1, "One")
                .with_book(2, "Two"),
            FakeOriginalFiles::default(),
        )
    }

    #[tokio::test]
    async fn progress_is_saved_as_a_1_based_chapter_and_clamped() {
        let s = service();
        s.save_progress(1, 0, 1.7).await.unwrap();
        let last = s.find(1).await.unwrap().last_read.unwrap();
        assert_eq!(last.index, 0);
        assert_eq!(last.progress, 1.0);
        assert_eq!(s.repo.progress_calls(), vec![(1, 1, 1.0)]);
    }

    #[tokio::test]
    async fn update_returns_the_book_as_listed() {
        let s = service();
        let book = s
            .update(1, BookEdit::from_input("New", "Me", "d"))
            .await
            .unwrap();
        assert_eq!(book.title, "New");
        assert_eq!(book.author.as_deref(), Some("Me"));
    }

    #[tokio::test]
    async fn update_of_a_missing_book_is_an_error() {
        let err = service()
            .update(9, BookEdit::from_input("x", "", ""))
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "book not found");
    }

    #[tokio::test]
    async fn delete_removes_the_book_and_its_original() {
        let s = service();
        s.delete(2).await.unwrap();
        assert_eq!(s.get(2).await.unwrap(), None);
        assert_eq!(s.files.removed(), vec![2]);
        assert_eq!(s.list().await.unwrap().len(), 1);
    }
}
