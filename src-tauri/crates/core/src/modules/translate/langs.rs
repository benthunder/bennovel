//! The languages, styles and genres a book is translated in.

use crate::ai_kit::AiError;

/// Target languages offered: English and Vietnamese.
pub const LANGS: &[&str] = &["en", "vi"];

pub const STYLES: &[&str] = &["literal", "natural", "literary", "casual"];

/// Genres a book can be set to (`ai_book_prefs`); forms of address follow them. '' is
/// none chosen.
pub const GENRES: &[&str] = &[
    "wuxia",
    "xianxia",
    "supernatural",
    "romance",
    "politics",
    "nonfiction",
];

/// The source language when the model finds it itself.
pub const AUTO: &str = "auto";

/// The one language a text is rewritten in (polished in its own language, not
/// translated): Vietnamese. A text already in another target language is not sent.
pub const REWRITE_LANG: &str = "vi";

/// Words that make up much of any English prose.
const EN_COMMON: &[&str] = &[
    "the", "and", "of", "to", "a", "in", "was", "he", "she", "it", "you", "i", "that", "his",
    "her", "is", "for", "with", "on", "as", "at", "had", "but", "not", "they", "my", "me",
];

/// Whether `text` is already written in `lang`, told on the device without the LLM.
/// Only English needs telling (Vietnamese is the language rewritten): Latin letters
/// with almost no marks, and the common English words make up much of it.
pub fn already_in(lang: &str, text: &str) -> bool {
    if lang != "en" {
        return false;
    }
    let (mut ascii, mut other) = (0usize, 0usize);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        if c.is_ascii_alphabetic() {
            ascii += 1;
        } else {
            other += 1;
        }
    }
    if ascii == 0 || other * 50 > ascii {
        return false;
    }
    let words: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphabetic() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.len() < 5 {
        return false;
    }
    let common = words
        .iter()
        .filter(|w| EN_COMMON.contains(&w.as_str()))
        .count();
    common * 100 >= words.len() * 15
}

/// Checks a request's target language and style.
pub fn check_target(lang: &str, style: &str) -> Result<(), AiError> {
    if !LANGS.contains(&lang) {
        return Err(AiError::Other(format!("unsupported language {lang}")));
    }
    if !STYLES.contains(&style) {
        return Err(AiError::Other(format!("unsupported style {style}")));
    }
    Ok(())
}

/// Refuses a rewrite into any language but Vietnamese: `text` already in `lang`.
pub fn check_rewrite(lang: &str, text: &str) -> Result<(), AiError> {
    if lang != REWRITE_LANG && already_in(lang, text) {
        return Err(AiError::RewriteViOnly);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_prose_is_told_apart_on_the_device() {
        let en = "The old man looked at the boy and he said that it was time to go.";
        assert!(already_in("en", en));
        assert!(!already_in(
            "en",
            "Lão nhân nhìn thiếu niên rồi nói đã đến lúc đi."
        ));
        assert!(!already_in("vi", en));
        assert!(matches!(
            check_rewrite("en", en),
            Err(AiError::RewriteViOnly)
        ));
        assert!(check_rewrite("vi", en).is_ok());
    }

    #[test]
    fn only_known_languages_and_styles_are_asked_for() {
        assert!(check_target("vi", "natural").is_ok());
        assert!(check_target("fr", "natural").is_err());
        assert!(check_target("en", "poetic").is_err());
    }
}
