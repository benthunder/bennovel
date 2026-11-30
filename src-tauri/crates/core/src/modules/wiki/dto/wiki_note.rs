/// What an entry's description said by a chapter, in one language (`wiki_notes`).
#[derive(Debug, Clone, PartialEq)]
pub struct WikiNote {
    pub entry_uid: String,
    pub lang: String,
    /// In reading order from 1.
    pub chapter: i64,
    pub summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_value() {
        let n = WikiNote {
            entry_uid: "e".into(),
            lang: "vi".into(),
            chapter: 1,
            summary: "s".into(),
        };
        assert_eq!(n.clone(), n);
    }
}
