use crate::shared::loose_id;
use serde::Deserialize;

/// An entry as the AI translated it: `id` is its place in the request.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TranslatedEntry {
    #[serde(deserialize_with = "loose_id")]
    pub id: usize,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_with_missing_fields_empty() {
        let e: TranslatedEntry = serde_json::from_str(r#"{"id":"0","name":"Lin"}"#).unwrap();
        assert_eq!((e.id, e.name.as_str(), e.summary.as_str()), (0, "Lin", ""));
    }
}
