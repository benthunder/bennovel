use crate::shared::lang_name;

/// The two lists the translation requests add to their facts.
pub fn shape(lang: &str) -> String {
    if lang == "vi" {
        return "\"people\": [{\"name\": tên gốc của nhân vật, \"gender\": male (nam), female (nữ) hoặc unknown (chưa rõ), \"age\": child (trẻ con), teen (thiếu niên), young adult (thanh niên), adult (trưởng thành), middle-aged (trung niên) hoặc elder (già)}] cho các nhân vật trong văn bản, và \"address\": [{\"from\": tên gốc người nói, \"to\": tên gốc người nghe, \"self_raw\": người nói tự xưng thế nào trong văn bản gốc, \"calls_raw\": người nói gọi người nghe thế nào trong văn bản gốc, \"self\": tự xưng trong bản tiếng Việt, \"calls\": cách gọi trong bản tiếng Việt, \"tone\": respectful (kính trọng), familiar (thân quen), intimate (thân mật), cold (lạnh nhạt), hostile (thù địch) hoặc playful (đùa cợt)}] cho từng cặp nói chuyện với nhau".into();
    }
    format!(
        "\"people\": [{{\"name\": original name of a character, \"gender\": male, female or unknown, \"age\": child, teen, young adult, adult, middle-aged or elder}}] for the characters in the text, and \"address\": [{{\"from\": original name of the speaker, \"to\": original name of the one spoken to, \"self_raw\": how the speaker refers to themself as written in the original text, \"calls_raw\": how the speaker calls the other as written in the original text, \"self\": the same in the {lang} translation, \"calls\": the same in the {lang} translation, \"tone\": respectful, familiar, intimate, cold, hostile or playful}}] for each pair who speak to each other",
        lang = lang_name(lang)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_the_people_and_their_address_in_the_prompts_language() {
        assert!(shape("vi").contains("tự xưng trong bản tiếng Việt"));
        assert!(shape("en").contains("the same in the English translation"));
    }
}
