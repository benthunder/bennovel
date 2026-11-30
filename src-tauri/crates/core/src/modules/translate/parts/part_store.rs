use crate::shared::AppError;
use std::future::Future;

/// Where a chapter's part replies are kept as they come back, and its draft written.
pub trait PartStore: Send + Sync {
    /// The reply kept for the part with `key`.
    fn get(&self, key: &str) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// Keeps a part's reply.
    fn put(&self, key: &str, reply: &str) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Writes a part's paragraphs into the draft at positions `start..`.
    fn place(
        &self,
        start: usize,
        blocks: &[String],
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

/// No store: nothing is kept.
impl PartStore for () {
    async fn get(&self, _key: &str) -> Result<Option<String>, AppError> {
        Ok(None)
    }

    async fn put(&self, _key: &str, _reply: &str) -> Result<(), AppError> {
        Ok(())
    }

    async fn place(&self, _start: usize, _blocks: &[String]) -> Result<(), AppError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn no_store_keeps_nothing() {
        ().put("k", "r").await.unwrap();
        assert_eq!(().get("k").await.unwrap(), None);
    }
}
