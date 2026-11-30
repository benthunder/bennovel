/// Guesses the book language from a sample of its text: Hangul → ko, Han/kana → zh,
/// Vietnamese letters → vi, anything else → en (the languages the schema allows).
pub fn detect_lang(sample: &str) -> &'static str {
    const VI: &str = "ăâđêôơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ";
    let (mut letters, mut hangul, mut han, mut vi) = (0usize, 0usize, 0usize, 0usize);
    for c in sample.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        match c as u32 {
            0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F => hangul += 1,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF => han += 1,
            _ => {
                if c.to_lowercase().any(|l| VI.contains(l)) {
                    vi += 1;
                }
            }
        }
    }
    if letters == 0 {
        "en"
    } else if hangul * 5 >= letters {
        "ko"
    } else if han * 5 >= letters {
        "zh"
    } else if vi * 50 >= letters {
        "vi"
    } else {
        "en"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_the_language_from_its_letters() {
        assert_eq!(detect_lang("Ngày xưa có một cô bé tên là Tấm."), "vi");
        assert_eq!(detect_lang("Once upon a time there was a girl."), "en");
        assert_eq!(detect_lang("很久很久以前，有一个女孩。"), "zh");
        assert_eq!(detect_lang("옛날 옛적에 한 소녀가 살았습니다."), "ko");
        assert_eq!(detect_lang(""), "en");
    }
}
