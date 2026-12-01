/// File extensions picked up from a folder (the formats the reader opens).
pub const BOOK_EXTENSIONS: &[&str] = &[
    "epub", "pdf", "txt", "text", "mobi", "azw3", "azw", "prc", "pdb", "fb2", "djvu", "djv", "chm",
    "docx", "odt", "rtf", "html", "htm", "xhtml", "mht", "mhtml", "md", "markdown",
];

/// Whether a file name has one of the book extensions.
pub fn is_book_file(name: &str) -> bool {
    let name = name.to_lowercase();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    BOOK_EXTENSIONS.contains(&ext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_book_files_by_extension() {
        assert!(is_book_file("Chương 1.TXT"));
        assert!(is_book_file("a.b.epub"));
        assert!(!is_book_file("cover.jpg"));
        assert!(!is_book_file("README"));
    }
}
