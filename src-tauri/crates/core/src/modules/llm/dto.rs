use serde::{Deserialize, Serialize};

/// The saved LLM. `provider` is the preset picked in the app ("openai", "custom"…).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LlmConfig {
    pub provider: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

/// The saved LLM as shown in the app: no key.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LlmSettings {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub has_key: bool,
}

impl From<LlmConfig> for LlmSettings {
    fn from(c: LlmConfig) -> Self {
        Self {
            has_key: !c.api_key.is_empty(),
            provider: c.provider,
            base_url: c.base_url,
            model: c.model,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_hide_the_key_and_go_out_in_camel_case() {
        let c: LlmConfig = serde_json::from_str(
            r#"{"provider":"openai","baseUrl":"u","apiKey":"sk","model":"m"}"#,
        )
        .unwrap();
        let v = serde_json::to_value(LlmSettings::from(c)).unwrap();
        assert_eq!((v["hasKey"].as_bool(), v.get("apiKey")), (Some(true), None));
    }
}
