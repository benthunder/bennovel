use super::{EntryMerge, WikiEntry};
use serde::Serialize;

/// After keeping a name: the entry, the paragraphs changed, and what smart merge finds now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetranslateKept {
    pub entry: WikiEntry,
    pub changed: usize,
    pub merge: EntryMerge,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let k = RetranslateKept {
            entry: WikiEntry::default(),
            changed: 1,
            merge: EntryMerge::default(),
        };
        assert_eq!(serde_json::to_value(&k).unwrap()["changed"], 1);
    }
}
