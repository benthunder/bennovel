use super::percent_decode;

/// A file's name without folders or extension. `name` can be a path or a
/// content:// URI: Android document ids encode the folders too
/// ("primary%3ANovels%2FChuong%201.txt").
pub fn file_stem(name: &str) -> String {
    let decoded = percent_decode(name);
    let last = decoded
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&decoded)
        .to_string();
    match last.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_name_without_extension() {
        assert_eq!(file_stem("/a/b/truyen.txt"), "truyen");
        assert_eq!(file_stem(r"C:\x\y.epub"), "y");
        assert_eq!(
            file_stem("content://x/document/T%E1%BA%A5m%20C%C3%A1m.epub"),
            "Tấm Cám"
        );
        assert_eq!(file_stem(".hidden"), ".hidden");
        assert_eq!(file_stem("noext"), "noext");
    }
}
