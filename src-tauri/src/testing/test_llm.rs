use bennovel_core::modules::llm::{LlmConfig, LlmConfigRepo};
use bennovel_infra::modules::llm::SeaOrmLlmConfigRepo;
use rusqlite::Connection;
use std::path::Path;

/// An LLM "openai" with key "sk-secret".
pub fn llm_config() -> LlmConfig {
    LlmConfig {
        provider: "openai".into(),
        base_url: "https://api.openai.com/v1".into(),
        api_key: "sk-secret".into(),
        model: "m".into(),
    }
}

/// Saves `config` as the library's LLM (no check against the API).
pub fn save_llm(conn: &Connection, config: &LlmConfig) {
    let path = Path::new(conn.path().unwrap());
    crate::shared::block_on_library(path, |db| async move {
        SeaOrmLlmConfigRepo::new(db).save(Some(config), 1).await
    })
    .expect("save llm");
}

/// The library's saved LLM.
pub fn saved_llm(conn: &Connection) -> Option<LlmConfig> {
    let path = Path::new(conn.path().unwrap());
    crate::shared::block_on_library(path, |db| async move {
        SeaOrmLlmConfigRepo::new(db).load().await
    })
    .expect("load llm")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::book;

    #[test]
    fn saves_and_reads_the_llm() {
        let (conn, _) = book("test-llm");
        assert!(saved_llm(&conn).is_none());
        save_llm(&conn, &llm_config());
        assert_eq!(saved_llm(&conn), Some(llm_config()));
    }
}
