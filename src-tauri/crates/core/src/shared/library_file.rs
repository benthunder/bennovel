use std::path::{Path, PathBuf};

/// The user's library file: `<data_dir>/library/<user>.sqlite3`. `user` is the signed-in
/// email, or empty for a guest.
pub fn library_file(data_dir: &Path, user: &str) -> PathBuf {
    let name: String = user
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'a'..='z' | '0'..='9' | '.' | '-' | '_' | '@' => c,
            _ => '_',
        })
        .collect();
    let name = if name.trim_matches(['.', '_']).is_empty() {
        "guest".to_string()
    } else {
        name
    };
    data_dir.join("library").join(format!("{name}.sqlite3"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_file_after_the_email() {
        let file = library_file(Path::new("/d"), " Me@Mail.com ");
        assert_eq!(file, Path::new("/d/library/me@mail.com.sqlite3"));
    }

    #[test]
    fn a_guest_or_unsafe_name_falls_back_to_guest() {
        assert_eq!(
            library_file(Path::new("/d"), ""),
            Path::new("/d/library/guest.sqlite3")
        );
        assert_eq!(
            library_file(Path::new("/d"), "../"),
            Path::new("/d/library/guest.sqlite3")
        );
        assert_eq!(
            library_file(Path::new("/d"), "a/b"),
            Path::new("/d/library/a_b.sqlite3")
        );
    }
}
