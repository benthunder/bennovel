use super::WIKI_LANG;

/// Relation types, as `from` to `to` ("A master_of B"). The app shows each in the
/// reading language and from the other side too ("B disciple of A"). Anything else is
/// a free relation in someone's own words.
pub const REL_TYPES: &[&str] = &[
    "master_of",
    "disciple_of",
    "parent_of",
    "child_of",
    "sibling_of",
    "spouse_of",
    "lover_of",
    "friend_of",
    "enemy_of",
    "member_of",
    "leader_of",
    "located_in",
    "owns",
    "has_level",
    "has_skill",
    "equivalent_to",
];
/// Words a model writes for a relation type in English or Vietnamese instead of its
/// code, so "sư phụ của", "Teacher" or "kẻ thù" land on the type, named the same way in
/// every language, and not on a free relation in a mix of languages.
const REL_WORDS: &[(&str, &[&str])] = &[
    (
        "master_of",
        &[
            "master",
            "teacher",
            "mentor",
            "sư phụ",
            "sư tôn",
            "thầy",
            "thầy giáo",
        ],
    ),
    (
        "disciple_of",
        &[
            "disciple",
            "student",
            "apprentice",
            "pupil",
            "đệ tử",
            "đồ đệ",
            "đồ nhi",
            "học trò",
            "học sinh",
        ],
    ),
    (
        "parent_of",
        &[
            "parent",
            "father",
            "mother",
            "cha",
            "bố",
            "mẹ",
            "phụ thân",
            "mẫu thân",
            "cha mẹ",
        ],
    ),
    (
        "child_of",
        &["child", "son", "daughter", "con", "con trai", "con gái"],
    ),
    (
        "sibling_of",
        &[
            "sibling",
            "brother",
            "sister",
            "anh em",
            "chị em",
            "anh trai",
            "em trai",
            "chị gái",
            "em gái",
            "huynh đệ",
            "tỷ muội",
            "huynh muội",
            "tỷ đệ",
        ],
    ),
    (
        "spouse_of",
        &[
            "spouse",
            "husband",
            "wife",
            "vợ",
            "chồng",
            "vợ chồng",
            "phu quân",
            "thê tử",
            "phu nhân",
        ],
    ),
    (
        "lover_of",
        &[
            "lover",
            "partner",
            "girlfriend",
            "boyfriend",
            "người yêu",
            "tình nhân",
            "người tình",
        ],
    ),
    (
        "friend_of",
        &[
            "friend",
            "ally",
            "allied",
            "allies",
            "alliance",
            "bạn",
            "bạn bè",
            "bằng hữu",
            "bạn thân",
            "đồng minh",
        ],
    ),
    (
        "enemy_of",
        &[
            "enemy",
            "rival",
            "foe",
            "nemesis",
            "kẻ thù",
            "kẻ địch",
            "đối thủ",
            "cừu nhân",
            "kẻ thù của",
        ],
    ),
    (
        "member_of",
        &[
            "member",
            "belongs to",
            "thành viên",
            "thuộc",
            "người của",
            "đệ tử của tông",
        ],
    ),
    (
        "leader_of",
        &[
            "leader",
            "head",
            "chief",
            "ruler",
            "lord",
            "thủ lĩnh",
            "tông chủ",
            "chưởng môn",
            "gia chủ",
            "bang chủ",
            "cốc chủ",
            "lãnh đạo",
        ],
    ),
    (
        "located_in",
        &[
            "located in",
            "inside",
            "part of",
            "nằm ở",
            "nằm trong",
            "thuộc vùng",
            "ở trong",
        ],
    ),
    (
        "owns",
        &[
            "owner",
            "owns",
            "has",
            "possesses",
            "sở hữu",
            "chủ nhân",
            "có",
        ],
    ),
    (
        "has_level",
        &["level", "realm", "rank", "cảnh giới", "cấp bậc", "tu vi"],
    ),
    (
        "equivalent_to",
        &[
            "equivalent",
            "equivalent to",
            "equals",
            "tương đương",
            "tương đương với",
            "ngang với",
            "ngang hàng",
        ],
    ),
    (
        "has_skill",
        &[
            "skill",
            "technique",
            "knows",
            "công pháp",
            "võ công",
            "kỹ năng",
            "chiêu thức",
            "bí thuật",
        ],
    ),
];

/// A relation type's code for `kind` ("Master of", "sư phụ của" → master_of), if it is
/// one.
pub fn rel_type(kind: &str) -> Option<&'static str> {
    let k = kind.trim().to_lowercase();
    let code = k.replace([' ', '-'], "_");
    if let Some(t) = REL_TYPES.iter().find(|t| **t == code) {
        return Some(t);
    }
    let k = k.replace('_', " ");
    let words = k
        .trim_end_matches(" with")
        .trim_end_matches(" to")
        .trim_end_matches(" of")
        .trim_end_matches(" của")
        .trim_start_matches("is ")
        .trim_start_matches("là ")
        .trim();
    REL_WORDS
        .iter()
        .find(|(_, w)| w.contains(&words))
        .map(|(t, _)| *t)
}

/// The words a free relation is kept with when the AI wrote it as an English code in a
/// Vietnamese wiki ("other", "seeks_to_negotiate"): the note says the rest.
pub const REL_VI_OTHER: &str = "liên quan đến";

/// A relation the AI wrote in English ("ally_of", "other", "seeks to negotiate") where
/// the wiki is Vietnamese: only letters of the plain Latin alphabet, which Vietnamese
/// words (with their marks) almost never are.
pub fn english_rel(kind: &str) -> bool {
    let k = kind.trim();
    k.chars().any(|c| c.is_ascii_alphabetic())
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ' ' | '-' | '/'))
}

/// A relation's kind as kept in a wiki written in `lang`: a type when it is one, else
/// the words given, but never an English code in a Vietnamese wiki.
pub fn rel_kind_in(kind: &str, lang: &str) -> String {
    match rel_type(kind) {
        Some(t) => t.to_string(),
        None if lang == WIKI_LANG && english_rel(kind) => REL_VI_OTHER.to_string(),
        None => kind.trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_type_by_code_or_words() {
        assert_eq!(rel_type("Master of"), Some("master_of"));
        assert_eq!(rel_type("sư phụ của"), Some("master_of"));
        assert_eq!(rel_type("disciple_of"), Some("disciple_of"));
        assert_eq!(rel_type("seeks to negotiate"), None);
    }

    #[test]
    fn a_vietnamese_wiki_keeps_no_english_codes() {
        assert_eq!(rel_kind_in("Teacher", "vi"), "master_of");
        assert_eq!(rel_kind_in("seeks_to_negotiate", "vi"), REL_VI_OTHER);
        assert_eq!(rel_kind_in(" cứu mạng ", "vi"), "cứu mạng");
        assert_eq!(rel_kind_in("saved by", "en"), "saved by");
    }
}
