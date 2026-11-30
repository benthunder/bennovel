use super::MergeGroup;
use serde::Serialize;

/// A book's AI merge run: its blocks by state, and the groups found so far.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MergeRun {
    pub novel_id: i64,
    pub total: i64,
    pub done: i64,
    pub failed: i64,
    pub queued: i64,
    pub running: i64,
    pub paused: i64,
    /// Why the run waits (or a block failed), as an `AiError` text.
    pub error: Option<String>,
    /// The groups of the blocks done, against the wiki as it is now.
    pub groups: Vec<MergeGroup>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let v = serde_json::to_value(MergeRun {
            novel_id: 3,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["novelId"], 3);
        assert!(v["groups"].as_array().unwrap().is_empty());
    }
}
