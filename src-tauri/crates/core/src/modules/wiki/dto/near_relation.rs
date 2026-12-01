/// A relation of a book's names table, by its ends' original names.
#[derive(Debug, Clone, PartialEq)]
pub struct NearRelation {
    pub from: String,
    pub kind: String,
    pub to: String,
    pub note: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_value() {
        let r = NearRelation {
            from: "a".into(),
            kind: "master_of".into(),
            to: "b".into(),
            note: String::new(),
        };
        assert_eq!(r.clone(), r);
    }
}
