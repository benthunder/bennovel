use super::StoredChapter;

/// A library book opened for reading: its chapters, without their text.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredBook {
    pub novel_id: i64,
    pub title: String,
    /// The book's own language.
    pub lang: String,
    /// The file format it was imported from ("epub", "pdf", ...).
    pub format: Option<String>,
    pub chapters: Vec<StoredChapter>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_whole() {
        let b = StoredBook {
            novel_id: 1,
            title: "T".into(),
            lang: "vi".into(),
            format: None,
            chapters: vec![],
        };
        assert_eq!(b.clone(), b);
    }
}
