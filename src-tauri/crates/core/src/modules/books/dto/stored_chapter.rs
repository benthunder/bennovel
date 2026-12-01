use super::ChapterNo;

/// A chapter of a library book, without its text.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredChapter {
    pub id: i64,
    /// Empty when the book gave none.
    pub title: String,
    pub number: Option<ChapterNo>,
    pub pages: Option<[u32; 2]>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_whole() {
        let c = StoredChapter {
            id: 1,
            title: String::new(),
            number: None,
            pages: Some([1, 2]),
        };
        assert_eq!(c.clone(), c);
    }
}
