use bennovel_core::shared::AppError;
use std::future::Future;

/// Runs core async work from sync legacy code.
// why: the caller may already run inside a runtime (the translate flow), where blocking
// on another future panics; a thread of its own with its own runtime never does.
pub fn block_on<T: Send, Fut: Future<Output = Result<T, AppError>>>(
    work: impl FnOnce() -> Fut + Send,
) -> Result<T, AppError> {
    std::thread::scope(|s| {
        s.spawn(|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| AppError::Other(e.to_string()))?;
            runtime.block_on(work())
        })
        .join()
        .map_err(|_| AppError::Other("async work panicked".into()))?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_inside_a_running_runtime() {
        let outer = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let n = outer.block_on(async { block_on(|| async { Ok(2) }) });
        assert_eq!(n.unwrap(), 2);
    }
}
