use bennovel_core::shared::AppError;
use bennovel_infra::DatabaseConnection;
use std::future::Future;
use std::path::Path;

/// Runs core work on the library file from sync legacy code.
// why: the caller may already run inside a runtime (the translate flow), where blocking
// on another future panics; a thread of its own with its own runtime never does.
pub fn block_on_library<T: Send, Fut: Future<Output = Result<T, AppError>>>(
    path: &Path,
    work: impl FnOnce(DatabaseConnection) -> Fut + Send,
) -> Result<T, AppError> {
    std::thread::scope(|s| {
        s.spawn(|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| AppError::Other(e.to_string()))?;
            runtime.block_on(async { work(bennovel_infra::connect(path).await?).await })
        })
        .join()
        .map_err(|_| AppError::Other("library work panicked".into()))?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_inside_a_running_runtime() {
        let path = crate::book::test_dir()
            .join(format!("block-on-library-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        crate::library::db::open(&path).unwrap();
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
