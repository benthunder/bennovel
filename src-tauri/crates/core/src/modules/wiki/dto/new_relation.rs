use std::collections::BTreeMap;

/// A relation to add; the repo gives it a uid.
#[derive(Debug, Clone, PartialEq)]
pub struct NewRelation {
    pub novel_id: i64,
    pub from_uid: String,
    pub to_uid: String,
    /// A type code, or a free relation's words.
    pub kind: String,
    /// A free relation's words per language.
    pub labels: BTreeMap<String, String>,
    pub note: String,
    pub first_chapter: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_value() {
        let r = NewRelation {
            novel_id: 1,
            from_uid: "a".into(),
            to_uid: "b".into(),
            kind: "friend_of".into(),
            labels: BTreeMap::new(),
            note: String::new(),
            first_chapter: None,
        };
        assert_eq!(r.clone(), r);
    }
}
