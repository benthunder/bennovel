use super::Passage;
use serde::Serialize;

/// The AI's proposal, for the user to keep, edit or drop.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RetranslateProposal {
    /// The entry it is for: the one asked about, or the one the selected words are.
    pub uid: Option<String>,
    /// The original as the text writes it.
    pub raw: String,
    /// The name used now in the translation.
    pub current: String,
    /// The name the AI gives.
    pub name: String,
    /// The kind of entry (for a new one).
    pub kind: String,
    pub why: String,
    pub contexts: Vec<Passage>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let p = RetranslateProposal {
            uid: None,
            raw: "r".into(),
            current: "c".into(),
            name: "n".into(),
            kind: "term".into(),
            why: String::new(),
            contexts: vec![],
        };
        let v = serde_json::to_value(&p).unwrap();
        assert!(v["uid"].is_null() && v["contexts"].is_array());
    }
}
