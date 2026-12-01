use super::{ChapterNo, Picture};

/// One chapter read from a book file, ready to store.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportChapter {
    /// 0-based place in the book.
    pub index: usize,
    pub number: Option<ChapterNo>,
    pub pages: Option<[u32; 2]>,
    pub title: String,
    pub words: i64,
    pub paragraphs: Vec<String>,
    /// Pictures met for the first time in this chapter, by key.
    pub pictures: Vec<(String, Picture)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_whole() {
        let c = ImportChapter {
            index: 0,
            number: None,
            pages: None,
            title: String::new(),
            words: 0,
            paragraphs: vec![],
            pictures: vec![],
        };
        assert_eq!(c.clone(), c);
    }
}
