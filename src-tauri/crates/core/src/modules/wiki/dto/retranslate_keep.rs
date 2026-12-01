use serde::Deserialize;

/// The translation of a name the user kept.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RetranslateKeep {
    pub uid: Option<String>,
    pub raw: String,
    pub name: String,
    pub kind: String,
    /// Other spellings to write over with `name` in the translations (the words selected).
    pub old: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_with_defaults() {
        let k: RetranslateKeep = serde_json::from_str(r#"{"name":"Lâm"}"#).unwrap();
        assert_eq!(k.name, "Lâm");
        assert!(k.old.is_empty());
    }
}
