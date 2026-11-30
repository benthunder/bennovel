/// A paragraph of a chapter (original or translation) as sentences.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paragraph {
    pub chapter_id: i64,
    pub position: i64,
    /// The chapter, in reading order from 1.
    pub number: i64,
    pub sentences: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_empty_by_default() {
        assert!(Paragraph::default().sentences.is_empty());
    }
}
