use super::{JunkReason, WikiEntry};
use serde::Serialize;

/// An entry smart merge offers to remove from the wiki, and why.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JunkEntry {
    pub entry: WikiEntry,
    pub reason: JunkReason,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_the_ui_reads_it() {
        let j = JunkEntry {
            entry: WikiEntry::default(),
            reason: JunkReason::Unmentioned,
        };
        let v = serde_json::to_value(&j).unwrap();
        assert_eq!(v["reason"], "unmentioned");
        assert!(v["entry"].is_object());
    }
}
