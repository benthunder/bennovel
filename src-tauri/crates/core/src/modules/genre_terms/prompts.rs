//! The genre terms' parts of a translation prompt.

/// How foreign names are written: every part of a book gets it.
pub fn names(lang: &str) -> &'static str {
    match lang {
        "vi" => "\nTên riêng: tên người, môn phái, địa danh trong bối cảnh Trung Hoa viết bằng Hán Việt, kể cả truyện võ hiệp Hàn Quốc dù bản gốc ghi tên theo tiếng Hàn hay phiên âm Latin (Sichuan / 사천 / 四川 → Tứ Xuyên; Namgung / 남궁 → Nam Cung; Demonic Sect / 마교 → Ma giáo); một người giữ đúng một tên Hán Việt suốt truyện. Chỉ địa danh, tên người, tổ chức của chính nước Nhật, Hàn, phương Tây (truyện hiện đại, bối cảnh ở đó) mới giữ nguyên tên gốc viết chữ Latin (東京 → Tokyo, 서울 → Seoul, California).\n",
        _ => "\nNames: Chinese places, people and sects in pinyin or their usual English name; Japanese and Korean ones in their usual romanisation (Tokyo, Seoul).\n",
    }
}

/// The header of the organisation kinds a part names.
pub fn suffix_head(lang: &str) -> &'static str {
    match lang {
        "vi" => "Loại tổ chức theo chữ cuối tên gốc (tên không có trong danh sách thì dịch theo bảng này, giữ đúng loại, không đổi phái thành tông hay ngược lại):\n",
        _ => "Kinds of organisation by the end of the original name:\n",
    }
}

/// The header of the terms a part names.
pub fn terms_head(lang: &str) -> &'static str {
    match lang {
        "vi" => "\nThuật ngữ có trong đoạn này (dịch đúng như sau, trừ khi danh sách tên riêng của truyện ghi khác):\n",
        _ => "\nTerms in this text (always write them this way, unless the book's own names say otherwise):\n",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_and_other_languages_differ() {
        assert!(names("vi").contains("Hán Việt"));
        assert!(names("en").contains("pinyin"));
        assert_ne!(suffix_head("vi"), suffix_head("en"));
        assert_ne!(terms_head("vi"), terms_head("en"));
    }
}
