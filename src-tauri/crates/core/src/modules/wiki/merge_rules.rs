//! How two entries that look like one are judged and merged: which to keep, and which
//! of the merged names may be written over in the translations.

use super::WikiEntry;
use crate::modules::replace_rules::Rule;
use crate::shared::{cosine_distance, detect_lang, embed, fold};

/// Two names whose letter trigrams are closer than this may be one name with a typo or
/// another spelling ("Tuyết Hui" / "Tuyết Huy").
pub const NEAR: f32 = 0.3;
/// A name for comparing: lower case, hyphens and punctuation as spaces, the marks kept
/// ("Seol-Hwi" = "seol hwi", but "Lý Tú" ≠ "Lý Tử").
pub fn key(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether an entry's Vietnamese name was translated (not the original kept as it is).
pub fn translated(e: &WikiEntry) -> bool {
    let n = e.shown();
    key(n) != key(&e.name) || !n.is_ascii()
}

/// Which of two entries to keep: the user's, then a translated name, then the one met
/// first, then the one with more aliases. True keeps `a`.
pub fn keep_first(a: &WikiEntry, b: &WikiEntry) -> bool {
    let score = |e: &WikiEntry| {
        (
            e.source == "user",
            translated(e),
            std::cmp::Reverse(e.first_chapter.unwrap_or(i64::MAX)),
            e.aliases.len(),
        )
    };
    score(a) >= score(b)
}

/// Whether `find` can be replaced by `to` as plain text without harming other words:
/// not a short one-word name, and not a part of `to` (it would be replaced inside it).
pub fn safe_find(find: &str, to: &str) -> bool {
    let long = find.contains(' ') || find.contains('-') || find.chars().count() >= 6;
    find.chars().count() >= 3 && long && find != to && !to.contains(find)
}

/// The names merging `from` into `into` writes over in the translations: the names `from` was written
/// with in the translation → the kept name. A name is left out when replacing it as
/// plain text would harm other words or other entries: a short one-word name, one the
/// kept name holds (it would be replaced inside the kept name), one that is another
/// live entry's name, or a title or nickname rather than the name misspelt (`rule_ok`).
pub fn rules_for(from: &WikiEntry, into: &WikiEntry, others: &[WikiEntry]) -> Vec<Rule> {
    let to = into.shown().to_string();
    let mut finds: Vec<String> = vec![from.shown().to_string(), from.name.trim().to_string()];
    finds.dedup();
    let taken = |f: &str| {
        others.iter().any(|o| {
            o.uid != from.uid && o.uid != into.uid && (o.shown() == f || o.name.trim() == f)
        })
    };
    finds
        .into_iter()
        .filter(|f| safe_find(f, &to) && rule_ok(f, &to) && !taken(f))
        .map(|find| Rule {
            find,
            replace: to.clone(),
        })
        .collect()
}

/// Whether the translated name `b` is close to `a` (as `suggest` judges a near name).
pub fn near(a: &str, b: &str) -> bool {
    let (ka, kb) = (key(a), key(b));
    if ka == kb {
        return true;
    }
    let wa: Vec<String> = fold(&ka).split_whitespace().map(String::from).collect();
    let wb: Vec<String> = fold(&kb).split_whitespace().map(String::from).collect();
    wa.len() >= 2
        && wa.len() == wb.len()
        && wa.iter().any(|w| wb.contains(w))
        && cosine_distance(&embed(a), &embed(b)) < NEAR
}

/// Whether `find` may become `to` as a replace rule: the same name written another way
/// ("Cổ Đại Viêm" → "Cố Đại Diễm", "Dạ Tô Quang" → "Dữ Tú Quang"), or an original name
/// the translation left as it was ("Gu Dae-yeom"), or any name while the kept one is not
/// translated yet (a later merge carries the rule on to its translation). A title or a nickname ("Hắc Ma Chiến
/// Quân" → "Cố Đại Diễm") is another word for the person, not a misspelling: replacing
/// it in the text would put the person's name where the story says the title.
pub fn rule_ok(find: &str, to: &str) -> bool {
    detect_lang(find) != "vi" || detect_lang(to) != "vi" || spelled_alike(find, to)
}

/// Whether two names are one written another way: the same number of words with half
/// of them the same, or few letters apart (marks, hyphens and case aside).
pub fn spelled_alike(a: &str, b: &str) -> bool {
    let (fa, fb) = (fold(&key(a)), fold(&key(b)));
    if fa == fb {
        return true;
    }
    let wa: Vec<&str> = fa.split_whitespace().collect();
    let wb: Vec<&str> = fb.split_whitespace().collect();
    if wa.len() == wb.len() && wa.iter().zip(&wb).filter(|(x, y)| x == y).count() * 2 >= wa.len() {
        return true;
    }
    let (ca, cb): (Vec<char>, Vec<char>) = (
        fa.chars().filter(|c| !c.is_whitespace()).collect(),
        fb.chars().filter(|c| !c.is_whitespace()).collect(),
    );
    let longest = ca.len().max(cb.len());
    longest > 0 && edits(&ca, &cb) * 3 <= longest
}

/// The letters to change, add or remove to turn `a` into `b`.
pub fn edits(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// Whether two original names are one written another way, more strictly than
/// `spelled_alike`: more than half of the words the same, or few letters apart
/// ("Heuk Bi" and "Ack Bi" are two people, though both end in "Bi").
pub fn raw_close(a: &str, b: &str) -> bool {
    let (fa, fb) = (fold(&key(a)), fold(&key(b)));
    if fa == fb {
        return true;
    }
    let wa: Vec<&str> = fa.split_whitespace().collect();
    let wb: Vec<&str> = fb.split_whitespace().collect();
    if wa.len() == wb.len() && wa.iter().zip(&wb).filter(|(x, y)| x == y).count() * 2 > wa.len() {
        return true;
    }
    let (ca, cb): (Vec<char>, Vec<char>) = (
        fa.chars().filter(|c| !c.is_whitespace()).collect(),
        fb.chars().filter(|c| !c.is_whitespace()).collect(),
    );
    let longest = ca.len().max(cb.len());
    longest > 0 && edits(&ca, &cb) * 4 <= longest
}

/// The original names of an entry: its name and aliases.
pub fn raws_of(e: &WikiEntry) -> impl Iterator<Item = &str> {
    std::iter::once(e.name.trim()).chain(e.aliases.iter().map(|a| a.trim()))
}

/// Whether two entries with near translated names are also near in the original:
/// a near translation of two different originals is two people (or places).
/// Names in other scripts (Han and a romanised one, or two Han names) can't be told
/// apart by their letters, so they don't count against the pair.
pub fn raws_close(a: &WikiEntry, b: &WikiEntry) -> bool {
    raws_of(a).any(|x| raws_of(b).any(|y| raw_close(x, y) || !latin_pair(x, y)))
}

/// Whether two names are both in Latin letters (so `raw_close` can judge them).
pub fn latin_pair(a: &str, b: &str) -> bool {
    let latin = |s: &str| matches!(detect_lang(s), "en" | "vi");
    latin(a) && latin(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(uid: &str, name: &str, vi: &str) -> WikiEntry {
        WikiEntry {
            uid: uid.into(),
            name: name.into(),
            names: [("vi".to_string(), vi.to_string())].into(),
            source: "ai".into(),
            ..Default::default()
        }
    }

    #[test]
    fn keys_ignore_case_and_hyphens_but_not_marks() {
        assert_eq!(key("Seol-Hwi"), key("seol hwi"));
        assert_ne!(key("Lý Tú"), key("Lý Tử"));
    }

    #[test]
    fn keeps_the_users_entry_then_the_translated_one() {
        let mut mine = entry("a", "Seol Hwi", "Seol Hwi");
        let ai = entry("b", "Seol-Hwi", "Tuyết Huy");
        assert!(!keep_first(&mine, &ai));
        mine.source = "user".into();
        assert!(keep_first(&mine, &ai));
    }

    #[test]
    fn short_names_and_parts_of_the_kept_name_are_never_replaced() {
        assert!(!safe_find("Lâm", "Lâm Động"));
        assert!(!safe_find("Lâm Đ", "Lâm Động"));
        assert!(safe_find("Lam Dong", "Lâm Động"));
    }

    #[test]
    fn rules_write_the_merged_names_as_the_kept_one() {
        let from = entry("a", "Seol-Hwi", "Tuyết Hui");
        let into = entry("b", "Seol Hwi", "Tuyết Huy");
        let rules = rules_for(&from, &into, &[from.clone(), into.clone()]);
        let finds: Vec<_> = rules.iter().map(|r| r.find.as_str()).collect();
        assert_eq!(finds, vec!["Tuyết Hui", "Seol-Hwi"]);
        assert!(rules.iter().all(|r| r.replace == "Tuyết Huy"));
    }

    #[test]
    fn a_name_inside_the_kept_one_or_too_short_gets_no_rule() {
        let a = entry("a", "Lin Dong", "Lâm Động");
        let b = entry("b", "Dong", "Động");
        let c = entry("c", "Xiao", "Tiểu");
        let all = [a.clone(), b.clone(), c.clone()];
        assert!(rules_for(&b, &a, &all).is_empty());
        assert!(rules_for(&c, &a, &all).is_empty());
    }

    #[test]
    fn a_title_is_not_a_misspelt_name() {
        assert!(rule_ok("Cổ Đại Viêm", "Cố Đại Diễm"));
        assert!(rule_ok("Dạ Tô Quang", "Dữ Tú Quang"));
        assert!(!rule_ok("Hắc Ma Chiến Quân", "Cố Đại Diễm"));
        assert!(!rule_ok("Hắc Ma Chiến Tướng", "Cố Đại Diễm"));
        assert!(!rule_ok("Thiếu chủ", "Tuyết Huy"));
        assert!(rule_ok("Gu Dae-yeom", "Cố Đại Diễm"));
    }

    #[test]
    fn near_and_close_names() {
        assert!(near("Tuyết Hui", "Tuyết Huy"));
        assert!(!near("Tuyết Huy", "Bạch Hổ"));
        assert!(raw_close("Seol-Hwi", "Seol Hwi"));
        assert!(raw_close("Gu Dae-yeom", "Gu Dae-yeon"));
        assert!(!raw_close("Heuk Bi", "Ack Bi"));
        assert_eq!(edits(&['a', 'b'], &['a', 'c', 'b']), 1);
    }
}
