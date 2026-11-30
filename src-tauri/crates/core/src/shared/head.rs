/// The first `chars` characters of `text`.
pub fn head(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_characters_not_bytes() {
        assert_eq!(head("Võ Đang", 4), "Võ Đ");
        assert_eq!(head("ab", 5), "ab");
    }
}
