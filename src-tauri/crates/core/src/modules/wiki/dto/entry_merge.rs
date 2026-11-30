use super::{MergeSuggestion, RawName};
use serde::Serialize;

/// Smart merge for one entry: the original names translated as its name, and the
/// entries that look like it.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EntryMerge {
    pub raws: Vec<RawName>,
    pub pairs: Vec<MergeSuggestion>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_by_default() {
        let m = EntryMerge::default();
        assert!(m.raws.is_empty() && m.pairs.is_empty());
    }
}
