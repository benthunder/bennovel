use bennovel_core::modules::llm::LlmService;
use bennovel_infra::modules::llm::{OpenAiClient, SeaOrmLlmConfigRepo};
use bennovel_infra::DatabaseConnection;

/// The LLM set on a library file.
pub fn llm_service(db: DatabaseConnection) -> LlmService<SeaOrmLlmConfigRepo, OpenAiClient> {
    LlmService::new(SeaOrmLlmConfigRepo::new(db), OpenAiClient)
}
