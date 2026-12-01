use serde::Deserialize;

/// A pair the user picked to merge.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePick {
    pub from_uid: String,
    pub into_uid: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_camel_case() {
        let p: MergePick = serde_json::from_str(r#"{"fromUid":"a","intoUid":"b"}"#).unwrap();
        assert_eq!((p.from_uid.as_str(), p.into_uid.as_str()), ("a", "b"));
    }
}
