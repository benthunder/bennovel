/// Key of a book's cover among its pictures (not a path any book uses).
pub const COVER_KEY: &str = ":cover";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_no_file_path() {
        assert!(COVER_KEY.starts_with(':'));
    }
}
