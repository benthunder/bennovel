//! Whether a name the AI found is a proper noun worth an entry.

use crate::shared::detect_lang;

/// Words that follow a name to make a family, sect, place or building of it ("Mặc
/// gia", "Lâm tộc", "Lin family"): the one lower-case word a proper noun may end with.
const NAME_SUFFIXES: &[&str] = &[
    "gia",
    "thị",
    "tộc",
    "phái",
    "môn",
    "tông",
    "giáo",
    "bang",
    "hội",
    "quốc",
    "triều",
    "thành",
    "trấn",
    "thôn",
    "sơn",
    "phong",
    "cốc",
    "động",
    "hồ",
    "giang",
    "hà",
    "hải",
    "châu",
    "đảo",
    "lâu",
    "các",
    "điện",
    "cung",
    "phủ",
    "viện",
    "tự",
    "quán",
    "trang",
    "đường",
    "đài",
    "uyển",
    "family",
    "clan",
    "sect",
    "city",
    "town",
    "village",
    "mountain",
    "peak",
    "valley",
    "lake",
    "river",
    "sea",
    "island",
    "palace",
    "hall",
    "temple",
    "manor",
    "kingdom",
    "empire",
    "dynasty",
    "academy",
    "pavilion",
    "tower",
    "house",
    "realm",
];

/// Whether `name`, in a script with capitals, is written as a proper noun: its first
/// word capitalised and, past one word, another capitalised word too ("Trần Bình An",
/// "núi Lạc Phách" fails the first, "Bé gái váy hồng" or "Tổ trạch" at the start of a
/// sentence fail the second), or a name with one of `NAME_SUFFIXES` ("Mặc gia"). None
/// for a script without capitals (Chinese…).
pub fn capitalised_name(name: &str) -> Option<bool> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let cap = |w: &str| -> Option<bool> {
        let c = w.chars().find(|c| c.is_alphabetic())?;
        (c.is_uppercase() || c.is_lowercase()).then(|| c.is_uppercase())
    };
    let first = words.iter().find_map(|w| cap(w))?;
    if !first {
        return Some(false);
    }
    let rest: Vec<&str> = words
        .iter()
        .skip(1)
        .copied()
        .filter(|w| cap(w).is_some())
        .collect();
    Some(
        rest.is_empty()
            || rest.iter().any(|w| cap(w) == Some(true))
            || (rest.len() == 1 && NAME_SUFFIXES.contains(&rest[0].to_lowercase().as_str())),
    )
}

/// Common nouns, pronouns, ways of calling someone and generic titles, lower case, that
/// the AI sometimes gives as a name or an alias: capitalised at the start of a sentence
/// ("Đường", "Hắn", "Master") or written in a script without capitals ("师父", "这家伙"),
/// they would pass for one. Never a wiki entry, an entry's translated name or an alias.
const COMMON_WORDS: &[&str] = &[
    // Vietnamese
    "đường",
    "con đường",
    "ngõ",
    "phố",
    "núi",
    "sông",
    "suối",
    "biển",
    "rừng",
    "làng",
    "nhà",
    "cửa",
    "kiếm",
    "đao",
    "linh khí",
    "chân khí",
    "tông môn",
    "môn phái",
    "sơn môn",
    "trời",
    "đất",
    "người",
    "tên",
    "gã",
    "hắn",
    "nàng",
    "chàng",
    "lão",
    "ông",
    "bà",
    "ta",
    "ngươi",
    "mình",
    "nó",
    "họ",
    "bọn họ",
    "chúng ta",
    "sư phụ",
    "sư tôn",
    "sư huynh",
    "sư tỷ",
    "sư đệ",
    "sư muội",
    "trưởng lão",
    "chưởng môn",
    "tông chủ",
    "lão già",
    "ông lão",
    "lão nhân",
    "tiểu tử",
    "thiếu niên",
    "thiếu nữ",
    "cô nương",
    "công tử",
    "tiểu thư",
    "thiếu gia",
    "lão gia",
    "tiền bối",
    "vãn bối",
    "đạo hữu",
    "các hạ",
    "đại ca",
    "đại nhân",
    "bệ hạ",
    "điện hạ",
    "hoàng thượng",
    "phu nhân",
    "cha",
    "mẹ",
    "phụ thân",
    "mẫu thân",
    "đứa bé",
    "tiểu cô nương",
    "kẻ đó",
    "người đó",
    "người này",
    "tên này",
    "tên kia",
    "gã này",
    // Titles and ways of calling someone: they stand for anyone holding them.
    "thánh nhân",
    "tông sư",
    "đại tông sư",
    "hòa thượng",
    "đại sư",
    "thiền sư",
    "đạo sĩ",
    "đạo trưởng",
    "chân nhân",
    "thượng nhân",
    "tiên sinh",
    "phu tử",
    "viện trưởng",
    "giáo chủ",
    "bang chủ",
    "thành chủ",
    "cung chủ",
    "trang chủ",
    // English
    "he",
    "she",
    "him",
    "her",
    "they",
    "it",
    "man",
    "woman",
    "boy",
    "girl",
    "master",
    "teacher",
    "elder",
    "senior",
    "junior",
    "sir",
    "lady",
    "lord",
    "brother",
    "sister",
    "father",
    "mother",
    "old man",
    "the old man",
    "this guy",
    "that guy",
    "this man",
    "road",
    "path",
    "way",
    "street",
    "sword",
    "mountain",
    "river",
    "city",
    "town",
    "village",
    "sect",
    "clan",
    "spirit energy",
    "qi",
    "saint",
    "sage",
    "monk",
    "grandmaster",
    // Chinese
    "他",
    "她",
    "它",
    "我",
    "你",
    "此人",
    "那人",
    "这人",
    "这家伙",
    "那家伙",
    "老头",
    "老者",
    "少年",
    "少女",
    "姑娘",
    "公子",
    "师父",
    "师尊",
    "师兄",
    "师姐",
    "师弟",
    "师妹",
    "前辈",
    "道友",
    "长老",
    "掌门",
    "宗主",
    "路",
    "道路",
    "山",
    "河",
    "城",
    "剑",
    "宗门",
    "灵气",
    "圣人",
    "宗师",
    "和尚",
    "大师",
    "真人",
    "道士",
    "先生",
    // Korean, Japanese
    "그",
    "그녀",
    "사부",
    "스승",
    "선배",
    "장로",
    "그놈",
    "彼",
    "彼女",
    "師匠",
    "先輩",
];

/// Demonstratives that make a description of whatever comes before them ("tên này",
/// "người kia", "lão già đó"): such a phrase is never a name.
const DEMONSTRATIVES: &[&str] = &["này", "kia", "đó", "ấy", "nọ", "đấy"];

/// Whether `s` is a common noun rather than a name: empty or one letter, a chapter's
/// heading, one of `COMMON_WORDS` (in any case), a phrase ending in a demonstrative
/// ("tên này"), or written in lower case in a script with capitals ("đường", "the old
/// man", "núi Lạc Phách"; `capitalised_name`).
pub fn common_noun(s: &str) -> bool {
    let t = s.trim();
    if t.chars().count() < 2 || chapter_heading(t) {
        return true;
    }
    let lower = t.to_lowercase();
    let lower = lower.trim_matches(|c: char| !c.is_alphanumeric());
    if COMMON_WORDS.contains(&lower) {
        return true;
    }
    let words: Vec<&str> = lower.split_whitespace().collect();
    if words.len() > 1 && words.last().is_some_and(|w| DEMONSTRATIVES.contains(w)) {
        return true;
    }
    capitalised_name(t) == Some(false)
}

/// Whether the AI's `name` (as the original writes it) with its `translated` form reads
/// as a proper noun: two letters at least, not a common word (`common_noun`), and
/// capitalised as a name wherever its script has capitals (`capitalised_name`: "núi",
/// "linh khí", "Bé gái váy hồng" are not), its translation too. A Chinese name has no
/// capitals, so its translation tells.
pub fn proper_noun(name: &str, translated: &str) -> bool {
    if name.trim().chars().count() < 2
        || chapter_heading(name)
        || chapter_heading(translated)
        || numbered(name)
        || common_noun(name)
        || (!translated.trim().is_empty() && common_noun(translated))
    {
        return false;
    }
    match capitalised_name(name) {
        Some(ok) => ok,
        None => capitalised_name(translated).unwrap_or(true),
    }
}

/// `aliases` without the common nouns among them (`common_noun`): "tên này", "hắn",
/// "the old man" stand for anyone, and the reader would mark them everywhere.
pub fn proper_aliases(aliases: Vec<String>) -> Vec<String> {
    aliases.into_iter().filter(|a| !common_noun(a)).collect()
}

/// Whether a name ends in a part number in brackets, as a chapter's title split over
/// several chapters does ("Those Who Leave Must Return (2)"): no name is written so.
pub fn numbered(name: &str) -> bool {
    let n = name.trim();
    let Some(inner) = n
        .strip_suffix(')')
        .and_then(|r| r.rsplit_once('('))
        .map(|(_, i)| i)
    else {
        return false;
    };
    !inner.trim().is_empty() && inner.trim().chars().all(|c| c.is_ascii_digit())
}

/// The kinds a chapter's title may be taken for by mistake. A character, a place or a
/// sect named as a chapter's title is still a name.
pub fn title_kind(kind: &str) -> bool {
    matches!(kind, "term" | "other")
}

/// Whether a paragraph (a segment's JSON content) is only a chapter's heading.
pub fn heading_paragraph(content: &str) -> bool {
    serde_json::from_str::<Vec<String>>(content)
        .map(|v| v.len() == 1 && chapter_heading(&v[0]))
        .unwrap_or(false)
}

/// The original name among `aliases` for an entry whose name is Vietnamese in a book
/// that is not: the translation sometimes writes the Vietnamese name as the original
/// ("Tuyết Huy", with "Seol-Hwi" as its other name).
pub fn raw_alias<'a>(name: &str, aliases: &'a [String]) -> Option<&'a str> {
    if detect_lang(name) != "vi" {
        return None;
    }
    aliases
        .iter()
        .map(|a| a.trim())
        .find(|a| a.chars().count() >= 2 && detect_lang(a) != "vi")
}

/// Words that head a chapter, volume or episode title ("Chapter 320", "Chương 12",
/// "Quyển 3", "Episode 4"), lower case.
const HEADINGS: &[&str] = &[
    "chapter",
    "chap",
    "ch",
    "chương",
    "chuong",
    "episode",
    "ep",
    "part",
    "phần",
    "volume",
    "vol",
    "quyển",
    "tập",
    "hồi",
    "book",
    "act",
    "arc",
    "prologue",
    "epilogue",
    "side story",
    "extra",
    "ngoại truyện",
    "phiên ngoại",
    "mở đầu",
    "kết thúc",
];

/// Whether a name is only a chapter's (or volume's, episode's) heading: a heading word
/// and a number ("Chapter 320", "Chương 318", "Ch. 5", "Quyển III"), "第三百二十章",
/// "제320화", or a number alone. The AI sometimes lists a chapter's title as a wiki entry;
/// it is not a name, and the wiki would fill with hundreds of them.
pub fn chapter_heading(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    if n.is_empty() {
        return false;
    }
    let original: Vec<char> = name.trim().chars().collect();
    // A number, a Roman one in capitals ("III", not "Mi"), or a Chinese one.
    let numeral = |s: &str| {
        let s = s.trim_start_matches(|c: char| c.is_whitespace() || ".:#-–—".contains(c));
        let first = s
            .split(|c: char| c.is_whitespace() || ":.-–—".contains(c))
            .next()
            .unwrap_or("");
        !first.is_empty()
            && (first.chars().all(|c| c.is_ascii_digit())
                || first.chars().all(|c| "IVXLC".contains(c))
                || first
                    .chars()
                    .all(|c| "一二三四五六七八九十百千零〇两".contains(c)))
    };
    if n.chars()
        .all(|c| c.is_ascii_digit() || c.is_whitespace() || ".:-#".contains(c))
    {
        return true;
    }
    if HEADINGS.iter().any(|h| {
        n.strip_prefix(h).is_some_and(|rest| {
            // "prologue", "ngoại truyện" alone are headings too.
            if rest.trim().is_empty() {
                return h.chars().count() > 4;
            }
            let rest: String = original.iter().skip(h.chars().count()).collect();
            rest.starts_with(|c: char| !c.is_alphabetic()) && numeral(&rest)
        })
    }) {
        return true;
    }
    // 第三百二十章, 第12回, 제320화, 320화, 12장
    let cjk = |s: &str| {
        s.chars()
            .all(|c| c.is_ascii_digit() || "一二三四五六七八九十百千零〇两".contains(c))
            && !s.is_empty()
    };
    if let Some(rest) = n.strip_prefix('第') {
        if let Some(num) = rest.strip_suffix(['章', '回', '节', '節', '卷', '话', '話', '集'])
        {
            return cjk(num.trim());
        }
    }
    let n = n.strip_prefix('제').unwrap_or(&n).trim();
    if let Some(num) = n.strip_suffix(['화', '장', '권']) {
        return cjk(num.trim());
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_nouns_are_told_from_names() {
        for w in [
            "tên này",
            "đường",
            "Đường",
            "Hắn",
            "người kia",
            "the old man",
            "Master",
            "这家伙",
            "sư phụ",
            "Sư phụ",
            "núi Lạc Phách",
        ] {
            assert!(common_noun(w), "{w}");
        }
        for w in [
            "Ly Châu động thiên",
            "Ninh Diêu",
            "Trần Bình An",
            "宁姚",
            "Lạc Phách sơn",
            "Baek Ho",
        ] {
            assert!(!common_noun(w), "{w}");
        }
    }

    #[test]
    fn chapter_headings_are_not_names() {
        for h in [
            "Chapter 320",
            "Chương 318",
            "Ch. 5",
            "chapter 12: The End",
            "Quyển III",
            "Tập 4",
            "Episode 7",
            "第三百二十章",
            "第12回",
            "제320화",
            "320화",
            "Prologue",
            "Ngoại truyện",
            "320",
            "Hồi 9",
        ] {
            assert!(chapter_heading(h), "{h}");
            assert!(!proper_noun(h, h), "{h}");
        }
        for n in [
            "Chapman",
            "Chương Hàm",
            "Lâm Động",
            "Cheok Myeong",
            "Volume Lord",
            "Book of Lies",
            "Tập Hiền Điện",
            "Phần Thiên Cốc",
            "Hồi Xuân Đan",
            "Act",
            "Mak Hwa",
            "Chương Mi",
            "Tập Di",
            "Phần Lý",
        ] {
            assert!(!chapter_heading(n), "{n}");
        }
    }

    #[test]
    fn a_title_split_over_chapters_is_numbered() {
        assert!(numbered("Those Who Leave Must Return (2)"));
        assert!(!numbered("Lin (the elder)"));
    }

    #[test]
    fn a_heading_paragraph_holds_only_a_heading() {
        assert!(heading_paragraph("[\"Chapter 3\"]"));
        assert!(!heading_paragraph("[\"Chapter 3\", \"Lin\"]"));
    }

    #[test]
    fn a_vietnamese_name_takes_its_original_from_the_aliases() {
        let aliases = vec!["Tuyết".to_string(), "Seol-Hwi".to_string()];
        assert_eq!(raw_alias("Tuyết Huy", &aliases), Some("Seol-Hwi"));
        assert_eq!(raw_alias("Seol-Hwi", &aliases), None);
    }

    #[test]
    fn proper_aliases_drop_common_nouns() {
        let kept = proper_aliases(vec!["hắn".into(), "Bạch Hổ".into()]);
        assert_eq!(kept, vec!["Bạch Hổ"]);
    }
}
