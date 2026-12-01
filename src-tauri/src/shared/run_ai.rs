use bennovel_core::shared::AppError;
use std::future::Future;

/// Runs an AI future on a blocking thread: `Chat` calls block on HTTP.
pub async fn run_ai<T: Send + 'static>(
    work: impl Future<Output = Result<T, AppError>> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(move || tauri::async_runtime::block_on(work))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn gives_back_the_result() {
        assert_eq!(run_ai(async { Ok(2) }).await.unwrap(), 2);
    }
}
