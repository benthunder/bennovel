use serde::Deserialize;

/// A relation as the AI writes it, by original names.
#[derive(Debug, Clone, Deserialize)]
pub struct AiRelation {
    pub from: String,
    pub to: String,
    pub relation: String,
    #[serde(default)]
    pub note: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_is_optional() {
        let r: AiRelation =
            serde_json::from_str(r#"{"from": "Lin", "to": "Mo", "relation": "friend"}"#).unwrap();
        assert_eq!((r.relation.as_str(), r.note.as_str()), ("friend", ""));
    }
}
