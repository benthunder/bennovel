use super::WikiMeta;
use serde::Deserialize;
use std::collections::BTreeMap;

/// An entry as the app sends it: a new one without `uid`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiEntryInput {
    #[serde(default)]
    pub uid: Option<String>,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub summaries: BTreeMap<String, String>,
    #[serde(default)]
    pub rank: Option<i64>,
    #[serde(default)]
    pub meta: WikiMeta,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_kind_and_name_are_required() {
        let i: WikiEntryInput =
            serde_json::from_str(r#"{"kind":"place","name":"Thanh Vân"}"#).unwrap();
        assert_eq!(i.uid, None);
        assert!(i.aliases.is_empty());
        assert_eq!(i.meta, WikiMeta::default());
    }
}
