/// New details of a book, already trimmed: no title keeps the old one, no author is "Unknown".
#[derive(Debug, Clone, PartialEq)]
pub struct BookEdit {
    pub title: Option<String>,
    pub author: Option<String>,
    pub description: String,
}

impl BookEdit {
    /// From what the user typed.
    pub fn from_input(title: &str, author: &str, description: &str) -> Self {
        let some = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
        Self {
            title: some(title),
            author: some(author),
            description: description.trim().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_title_and_author_become_none() {
        let edit = BookEdit::from_input("  ", "", " d ");
        assert_eq!(
            edit,
            BookEdit {
                title: None,
                author: None,
                description: "d".into()
            }
        );
    }

    #[test]
    fn trims_what_was_typed() {
        let edit = BookEdit::from_input(" T ", " A ", "");
        assert_eq!(edit.title.as_deref(), Some("T"));
        assert_eq!(edit.author.as_deref(), Some("A"));
    }
}
