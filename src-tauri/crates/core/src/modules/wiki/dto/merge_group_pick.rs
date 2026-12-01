use serde::Deserialize;

/// A group the user kept, maybe with another final name.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MergeGroupPick {
    pub into_uid: String,
    #[serde(default)]
    pub from_uids: Vec<String>,
    pub name: String,
    /// The right original name, when the user kept the AI's.
    #[serde(default)]
    pub raw: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ui_shape_with_defaults() {
        let p: MergeGroupPick =
            serde_json::from_str(r#"{"intoUid":"a","name":"Tuyết Huy"}"#).unwrap();
        assert_eq!(p.into_uid, "a");
        assert!(p.from_uids.is_empty() && p.raw.is_empty());
    }
}
