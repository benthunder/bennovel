//! Where a term stands in a text.

use crate::shared::fold;

pub fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0xAC00..=0xD7AF)
}

/// Chinese, Japanese and Korean letters, written without spaces between words.
pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        | 0xAC00..=0xD7AF | 0x20000..=0x2FA1F)
}

/// The language a spelling is written in, as far as its letters tell.
pub fn script(text: &str) -> &'static str {
    if text.chars().any(|c| ('\u{AC00}'..='\u{D7AF}').contains(&c)) {
        "ko"
    } else if text.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c)) {
        "ja"
    } else if text.chars().any(is_cjk) {
        "zh"
    } else {
        "vi"
    }
}

/// Whether the hit at `start..end` of `hay` is not part of a longer word. Only a term
/// whose ends are letters of a spaced script (Latin, Vietnamese) needs it.
pub fn whole_word(hay: &str, start: usize, end: usize) -> bool {
    let spaced = |c: char| c.is_alphanumeric() && !is_cjk(c);
    let first = hay[start..end].chars().next();
    let last = hay[start..end].chars().next_back();
    let before = hay[..start].chars().next_back();
    let after = hay[end..].chars().next();
    let ok_start = !first.is_some_and(spaced) || !before.is_some_and(spaced);
    let ok_end = !last.is_some_and(spaced) || !after.is_some_and(spaced);
    ok_start && ok_end
}

/// Whether `word` (Latin or Vietnamese, any case) stands as a whole word right after a
/// word that starts with a capital.
pub fn after_a_name(text: &str, word: &str) -> bool {
    let lower = text.to_lowercase();
    let w = word.to_lowercase();
    if lower.len() != text.len() {
        // why: lower-casing moved the offsets, so fall back to the text as written.
        return text.contains(word);
    }
    lower.match_indices(w.as_str()).any(|(i, m)| {
        if !whole_word(&lower, i, i + m.len()) {
            return false;
        }
        let before = text[..i].trim_end();
        if before.len() == text[..i].len() {
            return false;
        }
        before
            .split_whitespace()
            .next_back()
            .and_then(|p| p.chars().next())
            .is_some_and(|c| c.is_uppercase())
    })
}

/// Whether `phrase` and `name` share a word, ignoring case and Vietnamese marks.
pub fn shares_word(phrase: &str, name: &str) -> bool {
    let name = fold(name);
    let words: Vec<&str> = name.split_whitespace().collect();
    fold(phrase).split_whitespace().any(|w| words.contains(&w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_script() {
        assert_eq!(script("武当派"), "zh");
        assert_eq!(script("무당파"), "ko");
        assert_eq!(script("カタ"), "ja");
        assert_eq!(script("Võ Đang"), "vi");
    }

    #[test]
    fn a_spaced_word_must_stand_alone() {
        assert!(whole_word("a sect b", 2, 6));
        assert!(!whole_word("asect", 1, 5));
        assert!(whole_word("武当派", 3, 6));
    }

    #[test]
    fn an_ending_counts_after_a_capitalised_word() {
        assert!(after_a_name("the Wudang Sect left", "sect"));
        assert!(!after_a_name("the sect left", "sect"));
        assert!(shares_word("Vo Dang Tong", "Võ Đang phái"));
        assert!(!shares_word("Nga Mi", "Võ Đang"));
    }
}
