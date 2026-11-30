use super::WikiMeta;
use serde::Deserialize;

/// An entry as the AI writes it (a tool call or a JSON answer).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AiEntry {
    pub name: String,
    /// What the AI says the name is: "proper" or "common". A common noun is never kept,
    /// however the rest reads (`upsert_ai_entry`).
    #[serde(default)]
    pub noun: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub translated: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub rank: Option<i64>,
    #[serde(default)]
    pub meta: WikiMeta,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_name_is_required() {
        let e: AiEntry = serde_json::from_str(r#"{"name": "Lin"}"#).unwrap();
        assert_eq!(
            (e.name.as_str(), e.kind.as_str(), e.rank),
            ("Lin", "", None)
        );
    }
}
