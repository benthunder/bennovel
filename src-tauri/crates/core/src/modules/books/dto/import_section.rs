use super::ChapterNo;

/// A section of a book file as its table of contents gives it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportSection {
    pub label: Option<String>,
    /// Chapter number to show, when the book knows it.
    pub number: Option<ChapterNo>,
    /// First and last page, for paged books.
    pub pages: Option<[u32; 2]>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_nothing_known() {
        assert_eq!(ImportSection::default().label, None);
    }
}
