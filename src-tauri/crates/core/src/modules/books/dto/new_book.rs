use super::Picture;

/// A book about to be imported, before its chapters.
#[derive(Debug, Clone, PartialEq)]
pub struct NewBook {
    pub title: String,
    /// None for an unknown author.
    pub author: Option<String>,
    pub lang: String,
    pub chapters: usize,
    /// The file format ("epub", "pdf", ...).
    pub format: Option<String>,
    pub file_name: String,
    pub cover: Option<Picture>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_whole() {
        let b = NewBook {
            title: "T".into(),
            author: None,
            lang: "vi".into(),
            chapters: 1,
            format: None,
            file_name: "t.txt".into(),
            cover: None,
        };
        assert_eq!(b.clone(), b);
    }
}
