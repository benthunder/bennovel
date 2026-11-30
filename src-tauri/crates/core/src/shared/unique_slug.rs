use super::now_ms;

/// A URL-safe, unique-enough slug: ASCII words of `title` (60 chars at most) + the time.
pub fn unique_slug(title: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
        if s.len() >= 60 {
            break;
        }
    }
    let s = s.trim_matches('-');
    let millis = now_ms();
    if s.is_empty() {
        format!("book-{millis}")
    } else {
        format!("{s}-{millis}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_ascii_words_joined_by_dashes() {
        assert!(unique_slug("Hello, World!").starts_with("hello-world-"));
    }

    #[test]
    fn a_title_without_ascii_falls_back_to_book() {
        assert!(unique_slug("Tiên Nghịch").starts_with("ti-n-ngh-ch-"));
        assert!(unique_slug("仙逆").starts_with("book-"));
    }
}
