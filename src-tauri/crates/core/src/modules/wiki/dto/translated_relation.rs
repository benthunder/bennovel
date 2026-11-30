use crate::shared::loose_id;
use serde::Deserialize;

/// A relation's words as the AI translated them: `id` is its place in the request.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TranslatedRelation {
    #[serde(deserialize_with = "loose_id")]
    pub id: usize,
    #[serde(default)]
    pub label: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_label() {
        let r: TranslatedRelation =
            serde_json::from_str(r#"{"id":1,"label":"godfather"}"#).unwrap();
        assert_eq!((r.id, r.label.as_str()), (1, "godfather"));
    }
}
