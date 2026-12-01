use super::{MergeApplied, WikiEntry};
use serde::Serialize;

/// What "allow merge" on one entry did: the entry kept and what changed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllowedMerge {
    pub entry: WikiEntry,
    pub applied: MergeApplied,
    /// Original names taken in as the kept entry's aliases.
    pub adopted: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let a = AllowedMerge {
            entry: WikiEntry::default(),
            applied: MergeApplied::default(),
            adopted: 2,
        };
        assert_eq!(serde_json::to_value(a).unwrap()["adopted"], 2);
    }
}
