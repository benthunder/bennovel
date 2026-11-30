/// `text` with every `find` that stands as whole words (not inside a longer word)
/// written `to`; None when there is none.
pub fn replace_words(text: &str, find: &str, to: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut any = false;
    for (i, _) in text.match_indices(find) {
        if i < last {
            continue;
        }
        let before = text[..i].chars().next_back();
        let after = text[i + find.len()..].chars().next();
        let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        if word(before) || word(after) {
            continue;
        }
        out.push_str(&text[last..i]);
        out.push_str(to);
        last = i + find.len();
        any = true;
    }
    if !any {
        return None;
    }
    out.push_str(&text[last..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_whole_words_only() {
        assert_eq!(
            replace_words("Lin and Linh met Lin.", "Lin", "Lâm").as_deref(),
            Some("Lâm and Linh met Lâm.")
        );
        assert_eq!(replace_words("Linh", "Lin", "Lâm"), None);
    }
}
