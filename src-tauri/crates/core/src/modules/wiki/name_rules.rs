use std::collections::BTreeMap;

/// `items` trimmed, without blanks, repeats or `name` itself.
pub fn clean_list(items: impl IntoIterator<Item = String>, name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in items {
        let a = a.trim().to_string();
        if !a.is_empty() && a != name && !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// The words of a name, split at spaces and hyphens, in lower case: "Goo Jong-myung" →
/// goo, jong, myung.
pub fn name_words(s: &str) -> Vec<String> {
    s.split(|c: char| c.is_whitespace() || matches!(c, '-' | '‐' | '‑' | '·' | '・'))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// An alias that is only one word of one of the entry's longer names ("Minh" of "Cố
/// Tông Minh", "Myung" of "Goo Jong-myung"): such a word stands for many others in the
/// text (a sect "hệ Minh", another "Minh"), so it is never kept as an alias.
pub fn name_piece<'a>(alias: &str, full: impl IntoIterator<Item = &'a str>) -> bool {
    let a = name_words(alias);
    let [w] = a.as_slice() else { return false };
    full.into_iter().any(|n| {
        let ws = name_words(n);
        ws.len() > 1 && ws.iter().any(|x| x == w)
    })
}

/// Whether the user unlinked `word` from an entry (`blocked`), whatever its case.
pub fn is_blocked(blocked: &[String], word: &str) -> bool {
    let w = word.trim().to_lowercase();
    !w.is_empty() && blocked.iter().any(|b| b.trim().to_lowercase() == w)
}

/// `aliases` as kept: without the name itself, repeats, words the user unlinked and
/// pieces of the entry's longer names.
pub fn kept_aliases(
    aliases: &[String],
    name: &str,
    names: &BTreeMap<String, String>,
    blocked: &[String],
) -> Vec<String> {
    let full: Vec<&str> = std::iter::once(name)
        .chain(names.values().map(String::as_str))
        .collect();
    clean_list(aliases.iter().cloned(), name)
        .into_iter()
        .filter(|a| !is_blocked(blocked, a) && !name_piece(a, full.iter().copied()))
        .collect()
}

pub fn clean_names(names: BTreeMap<String, String>) -> BTreeMap<String, String> {
    names
        .into_iter()
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_list_drops_blanks_repeats_and_the_name() {
        let got = clean_list(["a ".into(), "Lin".into(), "a".into(), " ".into()], "Lin");
        assert_eq!(got, vec!["a"]);
    }

    #[test]
    fn a_single_word_of_a_longer_name_is_a_piece() {
        assert!(name_piece("Myung", ["Goo Jong-myung"]));
        assert!(!name_piece("Jong Myung", ["Goo Jong-myung"]));
        assert!(!name_piece("Lin", ["Lin"]));
    }

    #[test]
    fn kept_aliases_drop_blocked_words_and_name_pieces() {
        let names = BTreeMap::from([("vi".to_string(), "Cố Tông Minh".to_string())]);
        let got = kept_aliases(
            &[
                "Minh".into(),
                "Tiểu Cố".into(),
                "Lão Cố".into(),
                "Gu".into(),
            ],
            "Gu",
            &names,
            &["lão cố".into()],
        );
        assert_eq!(got, vec!["Tiểu Cố"]);
    }

    #[test]
    fn clean_names_drop_blanks() {
        let got = clean_names(BTreeMap::from([
            (" vi ".to_string(), " Lâm ".to_string()),
            ("en".to_string(), " ".to_string()),
        ]));
        assert_eq!(got, BTreeMap::from([("vi".to_string(), "Lâm".to_string())]));
    }

    #[test]
    fn blocked_words_ignore_case() {
        assert!(is_blocked(&["Tiểu Lâm".into()], " tiểu lâm "));
        assert!(!is_blocked(&["a".into()], " "));
    }
}
