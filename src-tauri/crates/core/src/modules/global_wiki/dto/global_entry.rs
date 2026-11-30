use serde::Serialize;

/// A live row of the global wiki, as the UI reads it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GlobalEntry {
    pub uid: String,
    pub source: String,
    pub dest: String,
    pub lang_source: String,
    pub lang_dest: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub extra_info: String,
    /// Epoch ms.
    pub updated_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_kind_as_type() {
        let e = GlobalEntry {
            uid: "u".into(),
            source: "Wudang".into(),
            dest: "Võ Đang".into(),
            lang_source: "en".into(),
            lang_dest: "vi".into(),
            kind: "faction".into(),
            extra_info: String::new(),
            updated_at: 1,
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["type"], "faction");
        assert_eq!(v["langDest"], "vi");
    }
}
