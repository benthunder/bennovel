//! Finding a name written another way: "Baek-ho", "Baek Ho" and "baekho" are one name.

use crate::shared::fold;

/// Marks between the words of a name that a text may drop or change.
fn is_join(c: char) -> bool {
    matches!(c, '-' | ' ' | '_' | '·')
}

/// A name with case, Vietnamese marks and the joins between its words dropped.
fn loose(text: &str) -> String {
    fold(text).chars().filter(|c| !is_join(*c)).collect()
}

/// `name` flattened as a store flattens a paragraph to look for it: only ASCII is lowered
/// (SQLite's `lower`), joins dropped; `spelled_in` then checks what it finds.
pub fn loose_ascii(name: &str) -> String {
    name.to_ascii_lowercase()
        .chars()
        .filter(|c| !is_join(*c))
        .collect()
}

/// The words of a text, folded (marks and case dropped, anything not a letter or digit
/// a gap).
fn loose_words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether `text` writes `name` another way: the same letters, split into words at other
/// places or joined by a hyphen ("Baek-ho" for "Baek Ho"), but whole words only, so
/// "Baek Hong" is not "Baek Ho". Scripts without spaces (Chinese) just compare the
/// flattened text.
pub fn spelled_in(text: &str, name: &str) -> bool {
    let target = loose(name);
    if target.chars().count() < 2 {
        return false;
    }
    if !name.chars().any(|c| c.is_ascii_alphabetic()) && !name.contains(' ') {
        return loose(text).contains(&target);
    }
    let words = loose_words(text);
    (0..words.len()).any(|i| {
        let mut joined = String::new();
        for w in &words[i..] {
            joined.push_str(w);
            if joined.len() >= target.len() {
                return joined == target;
            }
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_written_another_way_is_found_as_whole_words() {
        assert!(spelled_in("Then Baek-ho drew his sword.", "Baek Ho"));
        assert!(spelled_in("BAEKHO laughed.", "Baek-ho"));
        assert!(!spelled_in("Baek Hong laughed.", "Baek Ho"));
        assert!(!spelled_in("Abaek Ho laughed.", "Baek Ho"));
        assert!(spelled_in("他看着薛辉。", "薛辉"));
        assert!(!spelled_in("anything", "a"));
    }

    #[test]
    fn loose_ascii_lowers_ascii_and_drops_joins() {
        assert_eq!(loose_ascii("Baek-Ho Lâm"), "baekholâm");
    }
}
