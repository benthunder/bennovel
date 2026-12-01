use super::block_on;
use bennovel_core::shared::AppError;
use bennovel_infra::DatabaseConnection;
use std::future::Future;
use std::path::Path;

/// Runs core work on the library file from sync legacy code (`block_on`).
pub fn block_on_library<T: Send, Fut: Future<Output = Result<T, AppError>>>(
    path: &Path,
    work: impl FnOnce(DatabaseConnection) -> Fut + Send,
) -> Result<T, AppError> {
    block_on(|| async { work(bennovel_infra::connect(path).await?).await })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_inside_a_running_runtime() {
        let path = bennovel_book_files::testing::test_dir()
            .join(format!("block-on-library-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        drop(crate::testing::library_conn(&path));
        let outer = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let n = outer.block_on(async {
            block_on_library(&path, |db| async move {
                let all = crate::modules::wiki::learn_service(db).entries(1).await?;
                Ok(all.len())
            })
        });
        assert_eq!(n.unwrap(), 0);
    }
}
