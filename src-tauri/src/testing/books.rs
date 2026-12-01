use crate::modules::books::tauri_commands::AppBooksService;
use crate::modules::books::FsOriginalFiles;
use bennovel_core::modules::books::BooksService;
use bennovel_core::shared::AppError;
use bennovel_infra::modules::books::SeaOrmBooksRepo;
use std::future::Future;
use std::path::Path;

/// Runs library use cases (`BooksService`) on the library file at `path`.
pub fn books<T: Send, Fut: Future<Output = Result<T, AppError>>>(
    path: &Path,
    work: impl FnOnce(AppBooksService) -> Fut + Send,
) -> T {
    let files = FsOriginalFiles::new(path.to_path_buf());
    crate::shared::block_on_library(path, |db| {
        work(BooksService::new(SeaOrmBooksRepo::new(db), files))
    })
    .expect("books")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_library() {
        let (conn, id) = crate::testing::book("testing-books");
        let path = Path::new(conn.path().unwrap());
        let listed = books(path, |s| async move { s.list().await });
        assert!(listed.iter().any(|b| b.novel_id == id));
    }
}
