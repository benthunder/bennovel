use serde::{Deserialize, Serialize};

/// An original name the translation wrote as an entry's name (or close to it).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RawName {
    /// As the original writes it.
    pub raw: String,
    /// As the translation wrote it.
    pub translated: String,
    /// Chapters where the translation wrote it so, by number, the first ones.
    pub chapters: Vec<i64>,
    /// The entry whose name or alias it is, when one has it.
    pub entry_uid: Option<String>,
    /// The translation wrote exactly the entry's name (else a near spelling of it).
    pub exact: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_read_as_empty() {
        let r: RawName = serde_json::from_str(r#"{"raw":"Lin"}"#).unwrap();
        assert_eq!((r.raw.as_str(), r.entry_uid, r.exact), ("Lin", None, false));
    }
}
