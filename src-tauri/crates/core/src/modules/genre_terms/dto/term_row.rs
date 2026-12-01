/// One term of a TSV file: a source spelling (in script `src`), its kind and note, and
/// its name per target language.
#[derive(Debug, Clone, PartialEq)]
pub struct TermRow {
    pub term: String,
    pub src: String,
    pub kind: String,
    pub note: String,
    /// (target language, name).
    pub values: Vec<(String, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_value() {
        let r = TermRow {
            term: "A".into(),
            src: "vi".into(),
            kind: "term".into(),
            note: String::new(),
            values: vec![("vi".into(), "B".into())],
        };
        assert_eq!(r.clone(), r);
    }
}
