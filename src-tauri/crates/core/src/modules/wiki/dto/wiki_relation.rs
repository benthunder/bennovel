use serde::Serialize;
use std::collections::BTreeMap;

/// A link between two entries ("master_of", or free words).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WikiRelation {
    pub uid: String,
    pub from_uid: String,
    pub to_uid: String,
    /// A relation type code, or a free relation's words as first written.
    pub kind: String,
    /// A free relation's words per language.
    pub labels: BTreeMap<String, String>,
    pub note: String,
    pub first_chapter: Option<i64>,
    pub first_chapter_shown: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let r = WikiRelation {
            uid: "r".into(),
            from_uid: "a".into(),
            to_uid: "b".into(),
            kind: "friend_of".into(),
            labels: BTreeMap::new(),
            note: String::new(),
            first_chapter: Some(2),
            first_chapter_shown: None,
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["fromUid"], "a");
        assert_eq!(v["firstChapter"], 2);
    }
}
