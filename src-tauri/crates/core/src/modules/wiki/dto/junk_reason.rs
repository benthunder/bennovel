use serde::Serialize;

/// Why an entry looks like it does not belong in the wiki.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JunkReason {
    /// A common noun, a title or a way of calling someone, not a name (`common_noun`).
    CommonNoun,
    /// No translated chapter wrote it. Not picked until the user ticks it.
    Unmentioned,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_snake_case() {
        assert_eq!(
            serde_json::to_value(JunkReason::CommonNoun).unwrap(),
            "common_noun"
        );
    }
}
