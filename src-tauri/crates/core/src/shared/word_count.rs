/// Words for `word_count`: whitespace-separated words, with each Han/kana/Hangul
/// character counted as one (those scripts don't put spaces between words).
pub fn word_count(text: &str) -> i64 {
    let mut n = 0i64;
    for word in text.split_whitespace() {
        let cjk = word
            .chars()
            .filter(|&c| matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF))
            .count();
        n += if cjk > 0 { cjk as i64 } else { 1 };
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_words_and_each_chinese_character() {
        assert_eq!(word_count("Lâm Động đến."), 3);
        assert_eq!(word_count("林动 来到"), 4);
    }
}
