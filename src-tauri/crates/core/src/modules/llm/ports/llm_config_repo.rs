use super::super::LlmConfig;
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: the LLM saved in the library (never synced).
pub trait LlmConfigRepo: Send + Sync {
    fn load(&self) -> impl Future<Output = Result<Option<LlmConfig>, AppError>> + Send;

    /// Saves the LLM as given at `now` (ms); None forgets it.
    fn save(
        &self,
        config: Option<&LlmConfig>,
        now: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeLlmConfigRepo;

    fn assert_port<T: LlmConfigRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeLlmConfigRepo::default());
    }
}
