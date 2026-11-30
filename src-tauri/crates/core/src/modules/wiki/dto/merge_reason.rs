use serde::Serialize;

/// Why two entries look like one; the surest first.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum MergeReason {
    /// The same Vietnamese name.
    SameName,
    /// The same original name, or one's original name is the other's Vietnamese name.
    SameRaw,
    /// Names that differ by a letter or a mark. Not picked until the user ticks it.
    NearName,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_snake_case_and_orders_surest_first() {
        assert_eq!(
            serde_json::to_string(&MergeReason::SameRaw).unwrap(),
            "\"same_raw\""
        );
        assert!(MergeReason::SameName < MergeReason::NearName);
    }
}
