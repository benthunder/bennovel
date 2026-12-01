use super::WikiMeta;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// An entry as the AI writes it (a tool call or a JSON answer).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AiEntry {
    pub name: String,
    /// The `#id` of the known entry this one is, as the names list showed it; empty
    /// for a new name or when the AI is not sure.
    #[serde(default, deserialize_with = "any_id")]
    pub id: String,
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

impl AiEntry {
    /// `id` without its `#` and spaces.
    pub fn short_id(&self) -> &str {
        self.id.trim().trim_start_matches('#').trim()
    }
}

/// An id the AI wrote as a string or a number ("1234", 1234, null).
fn any_id<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(s) => s,
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    })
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

    #[test]
    fn the_id_may_come_as_a_string_or_a_number() {
        let id = |j: &str| {
            serde_json::from_str::<AiEntry>(j)
                .unwrap()
                .short_id()
                .to_string()
        };
        assert_eq!(id(r##"{"name": "Lin", "id": "#ab12cd34"}"##), "ab12cd34");
        assert_eq!(id(r#"{"name": "Lin", "id": 12345678}"#), "12345678");
        assert_eq!(id(r#"{"name": "Lin", "id": null}"#), "");
        assert_eq!(id(r#"{"name": "Lin"}"#), "");
    }
}
