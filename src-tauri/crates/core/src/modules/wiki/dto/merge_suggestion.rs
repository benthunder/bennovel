use super::{MergeReason, WikiEntry};
use crate::modules::replace_rules::Rule;
use serde::Serialize;

/// Two entries that look like one, for the user to review.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeSuggestion {
    /// The entry that goes away: its names become the kept one's aliases.
    pub from: WikiEntry,
    /// The entry that is kept, with its name.
    pub into: WikiEntry,
    pub reason: MergeReason,
    /// The names the merge will write over in the translations (find → replace).
    pub rules: Vec<Rule>,
    /// More about why, when there is something to say.
    pub note: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let s = MergeSuggestion {
            from: WikiEntry::default(),
            into: WikiEntry::default(),
            reason: MergeReason::SameName,
            rules: vec![],
            note: String::new(),
        };
        let v = serde_json::to_value(s).unwrap();
        assert_eq!(v["reason"], "same_name");
        assert!(v["into"].is_object());
    }
}
