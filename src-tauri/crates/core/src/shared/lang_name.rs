/// A language code as the prompts name it ("ko" → "Korean"); unknown codes stay as they are.
pub fn lang_name(code: &str) -> &str {
    match code {
        "en" => "English",
        "vi" => "Vietnamese",
        "zh" => "Chinese",
        "ko" => "Korean",
        "ja" => "Japanese",
        "auto" => "the source language",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_known_codes_and_keeps_others() {
        assert_eq!(lang_name("ko"), "Korean");
        assert_eq!(lang_name("auto"), "the source language");
        assert_eq!(lang_name("fr"), "fr");
    }
}
