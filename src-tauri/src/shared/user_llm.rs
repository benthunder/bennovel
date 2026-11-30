use super::{sqlite_err, with_library};
use crate::library::llm;
use bennovel_core::ai_kit::{AiError, Chat};
use bennovel_core::shared::AppError;
use std::path::PathBuf;
use std::sync::Arc;

/// The LLM the user set up for this library; `llm-not-set` without one.
pub async fn user_llm(path: PathBuf) -> Result<Arc<dyn Chat>, AppError> {
    let config = with_library(path, |conn| llm::load(conn).map_err(sqlite_err)).await?;
    let config = config.ok_or(AiError::NotSet)?;
    Ok(Arc::new(llm::OpenAi::new(config)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_library_without_an_llm_says_so() {
        let path = crate::book::test_dir().join(format!("user-llm-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let err = user_llm(path).await.err().unwrap();
        assert_eq!(err.to_string(), "llm-not-set");
    }
}
