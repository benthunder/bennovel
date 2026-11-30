use serde::Deserialize;

/// A row as the UI sends it; no `uid` adds one.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalInput {
    pub uid: Option<String>,
    pub source: String,
    pub dest: String,
    pub lang_source: String,
    pub lang_dest: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub extra_info: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_and_extra_info_are_optional() {
        let i: GlobalInput =
            serde_json::from_str(r#"{"source":"a","dest":"b","langSource":"en","langDest":"vi"}"#)
                .unwrap();
        assert_eq!(i.kind, "");
        assert_eq!(i.uid, None);
    }
}
