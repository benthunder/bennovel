//! How entries and relations read in the prompts to the model.

use super::relation_kind::rel_type;
use super::{WikiEntry, WikiRelation};

/// How a relation reads in a prompt (English words for the types).
pub fn rel_words(r: &WikiRelation, lang: &str) -> String {
    match rel_type(&r.kind) {
        Some(t) if lang == "vi" => rel_vi(t).to_string(),
        Some(t) => t.replace('_', " "),
        None => r
            .labels
            .get(lang)
            .cloned()
            .unwrap_or_else(|| r.kind.clone()),
    }
}

/// A relation type in the words of a Vietnamese prompt ("A là sư phụ của B").
fn rel_vi(code: &str) -> &'static str {
    match code {
        "master_of" => "là sư phụ của",
        "disciple_of" => "là đệ tử của",
        "parent_of" => "là cha mẹ của",
        "child_of" => "là con của",
        "sibling_of" => "là anh chị em của",
        "spouse_of" => "là vợ / chồng của",
        "lover_of" => "là người yêu của",
        "friend_of" => "là bạn của",
        "enemy_of" => "là kẻ thù của",
        "member_of" => "là thành viên của",
        "leader_of" => "là người đứng đầu",
        "located_in" => "nằm trong",
        "owns" => "sở hữu",
        "has_level" => "đang ở cảnh giới / cấp bậc",
        "has_skill" => "biết",
        "equivalent_to" => "tương đương với",
        _ => "liên quan đến",
    }
}

/// A kind in the words of a Vietnamese prompt.
fn kind_vi(kind: &str) -> &str {
    match kind {
        "character" => "nhân vật",
        "place" => "địa danh",
        "faction" => "thế lực",
        "item" => "vật phẩm",
        "level" => "cảnh giới / cấp bậc",
        "skill" => "công pháp / chiêu thức",
        "term" => "thuật ngữ",
        "other" => "khác",
        k => k,
    }
}

/// An entry in the names list of a prompt, its exact name only (no alias): "- 林动 →
/// Lâm Động (nhân vật); cảnh giới: Kim Đan, hậu kỳ", "- 金丹 → Kim Đan (cảnh giới;
/// Luyện khí sĩ, bậc 9)".
pub fn entry_line(e: &WikiEntry, shown: &str, vi: bool) -> String {
    let m = &e.meta;
    let stage = || -> String {
        match (m.stage_name.is_empty(), m.stage) {
            (false, _) => format!(", {}", m.stage_name),
            (true, Some(n)) if vi => format!(", bậc nhỏ {n}"),
            (true, Some(n)) => format!(", stage {n}"),
            _ => String::new(),
        }
    };
    let mut kind = match vi {
        true => kind_vi(&e.kind).to_string(),
        false => e.kind.clone(),
    };
    if e.kind == "level" {
        let mut on = Vec::new();
        if !m.system.is_empty() {
            on.push(m.system.clone());
        }
        if let Some(r) = e.rank {
            on.push(if vi {
                format!("bậc {r}")
            } else {
                format!("rank {r}")
            });
        }
        if !on.is_empty() {
            kind = format!("{kind}; {}{}", on.join(", "), stage());
        }
    }
    let mut s = format!("- {shown} ({kind})");
    if e.kind == "character" && !m.level.is_empty() {
        let w = if vi { "cảnh giới" } else { "level" };
        s.push_str(&format!("; {w}: {}{}", m.level, stage()));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: &str) -> WikiEntry {
        WikiEntry {
            kind: kind.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_level_says_its_ladder_and_a_character_its_level() {
        let mut kd = entry("level");
        kd.meta.system = "Luyện khí sĩ".into();
        kd.meta.stage = Some(9);
        kd.rank = Some(9);
        assert_eq!(
            entry_line(&kd, "Kim Đan → Kim Đan", true),
            "- Kim Đan → Kim Đan (cảnh giới / cấp bậc; Luyện khí sĩ, bậc 9, bậc nhỏ 9)"
        );
        let mut nd = entry("character");
        nd.meta.level = "Nguyên Anh".into();
        nd.meta.stage_name = "trung kỳ".into();
        assert_eq!(
            entry_line(&nd, "Ninh Diêu", true),
            "- Ninh Diêu (nhân vật); cảnh giới: Nguyên Anh, trung kỳ"
        );
        assert_eq!(entry_line(&entry("place"), "X", false), "- X (place)");
    }

    #[test]
    fn a_relation_reads_as_its_type_or_its_own_words() {
        let r = |kind: &str| WikiRelation {
            uid: "r".into(),
            from_uid: "a".into(),
            to_uid: "b".into(),
            kind: kind.into(),
            labels: [("vi".to_string(), "ân nhân".to_string())].into(),
            note: String::new(),
            first_chapter: None,
            first_chapter_shown: None,
        };
        assert_eq!(rel_words(&r("master_of"), "vi"), "là sư phụ của");
        assert_eq!(rel_words(&r("master_of"), "en"), "master of");
        assert_eq!(rel_words(&r("saved by"), "vi"), "ân nhân");
        assert_eq!(rel_words(&r("saved by"), "en"), "saved by");
    }
}
