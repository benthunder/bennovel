use serde::Serialize;

/// A name of a book's names table: an entry's name or alias, with its translation.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearName {
    pub raw: String,
    pub translated: String,
    pub kind: String,
    pub entry_uid: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let n = NearName {
            raw: "a".into(),
            translated: "b".into(),
            kind: "character".into(),
            entry_uid: "u".into(),
        };
        assert_eq!(serde_json::to_value(n).unwrap()["entryUid"], "u");
    }
}
