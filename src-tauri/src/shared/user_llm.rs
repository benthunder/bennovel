use super::open_library;
use crate::modules::llm::llm_service;
use bennovel_core::ai_kit::Chat;
use bennovel_core::shared::AppError;
use std::path::PathBuf;
use std::sync::Arc;

/// The LLM the user set up for this library; `llm-not-set` without one.
pub async fn user_llm(path: PathBuf) -> Result<Arc<dyn Chat>, AppError> {
    llm_service(open_library(&path).await?).chat().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_library_without_an_llm_says_so() {
        let path = bennovel_book_files::testing::test_dir()
            .join(format!("user-llm-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let err = user_llm(path).await.err().unwrap();
        assert_eq!(err.to_string(), "llm-not-set");
    }
}
