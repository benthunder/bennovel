/// A copy of a picked book file, made before its import so the reader can show its
/// pages later; kept as the book's original once the import is done.
#[derive(Debug, Clone, PartialEq)]
pub struct StagedOriginal {
    /// Where the copy is now.
    pub path: String,
    /// Its extension ("pdf", "djvu"), kept in the original's name.
    pub ext: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_path_and_extension() {
        let a = StagedOriginal {
            path: "t.pdf".into(),
            ext: "pdf".into(),
        };
        assert_eq!(a.clone(), a);
    }
}
