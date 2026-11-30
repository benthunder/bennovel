//! Translating one name again, the pure part: passages cut around the name, the entry
//! the selected words are, and the request as sent.

use super::merge_rules::key;
use super::{Passage, WikiEntry, WIKI_LANG};

/// Sentences taken on each side of the one holding the name.
const AROUND: usize = 1;
/// A passage side (original or translation) is cut to this many letters.
const PASSAGE: usize = 600;

pub(crate) fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n).collect();
    out.push('…');
    out
}

/// The sentences `at - AROUND ..= at + AROUND`, joined.
fn window(list: &[String], at: usize) -> String {
    let from = at.saturating_sub(AROUND);
    let to = (at + AROUND + 1).min(list.len());
    list[from..to].join(" ")
}

/// The passage around sentence `at` of one side, and the same place on the other side:
/// the same sentence when both have as many, else the whole paragraph.
pub(crate) fn pair(found: &[String], at: usize, other: &[String]) -> (String, String) {
    let mine = window(found, at);
    let theirs = if other.len() == found.len() {
        window(other, at)
    } else {
        other.join(" ")
    };
    (cut(&mine, PASSAGE), cut(&theirs, PASSAGE))
}

/// The entry the selected words are: its translated name, original name or an alias.
pub(crate) fn entry_for(all: &[WikiEntry], text: &str) -> Option<WikiEntry> {
    let k = key(text);
    if k.is_empty() {
        return None;
    }
    all.iter()
        .find(|e| key(e.shown()) == k)
        .or_else(|| {
            all.iter()
                .find(|e| key(&e.name) == k || e.aliases.iter().any(|a| key(a) == k))
        })
        .cloned()
}

/// How the book's translation renders other names (original → Vietnamese), for the AI
/// to follow: entries of the same kind first, only those it renders differently.
pub(crate) fn style_examples(
    all: &[WikiEntry],
    kind: &str,
    skip: Option<&str>,
    n: usize,
) -> Vec<String> {
    let mut pairs: Vec<(&WikiEntry, &str)> = all
        .iter()
        .filter(|e| Some(e.uid.as_str()) != skip)
        .filter_map(|e| {
            let vi = e.names.get(WIKI_LANG)?.trim();
            (!vi.is_empty() && vi != e.name.trim()).then_some((e, vi))
        })
        .collect();
    pairs.sort_by_key(|(e, _)| e.kind != kind);
    pairs
        .into_iter()
        .take(n)
        .map(|(e, vi)| format!("{} → {vi}", e.name.trim()))
        .collect()
}

/// Whether `name` is one the AI must not give again: the current one, a rejected one,
/// or the original written unchanged.
pub(crate) fn not_new(name: &str, current: &str, raw: &str, avoid: &[String]) -> bool {
    let k = key(name);
    k.is_empty()
        || k == key(current)
        || (!raw.trim().is_empty() && k == key(raw))
        || avoid.iter().any(|a| key(a) == k)
}

/// The request for a name: as translated now, rejected names, what the wiki knows, the
/// translation's style and the passages (`picked`: the first is where the user selected).
pub(crate) fn request(
    entry: Option<&WikiEntry>,
    current: &str,
    found: &[Passage],
    avoid: &[String],
    examples: &[String],
    picked: bool,
) -> String {
    let mut lines = vec![format!("Name as translated now (give another): {current}")];
    if !avoid.is_empty() {
        lines.push(format!(
            "Rejected already (give another): {}",
            avoid.join(", ")
        ));
    }
    if let Some(e) = entry {
        lines.push(format!("Original in the wiki: {}", e.name));
        if !e.aliases.is_empty() {
            lines.push(format!("Other names: {}", e.aliases.join(", ")));
        }
        lines.push(format!("Kind: {}", e.kind));
        if let Some(s) = e
            .summaries
            .get(WIKI_LANG)
            .or_else(|| e.summaries.values().next())
        {
            lines.push(format!("Wiki: {}", cut(s, 300)));
        }
    }
    if !examples.is_empty() {
        lines.push(format!(
            "How this translation renders other names: {}",
            examples.join("; ")
        ));
    }
    if found.is_empty() {
        lines.push("No passage found.".into());
    }
    for (i, c) in found.iter().enumerate() {
        lines.push(format!(
            "[{}] Chapter {}{}\nOriginal: {}\nVietnamese now: {}",
            i + 1,
            c.chapter,
            if picked && i == 0 {
                " (the passage the user selected the words in: read this one first)"
            } else {
                ""
            },
            c.raw,
            c.translated
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wiki_entry;

    fn list(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_passage_is_the_sentence_and_its_neighbours_on_both_sides() {
        let raw = list(&["A.", "B.", "C.", "D."]);
        let vi = list(&["a.", "b.", "c.", "d."]);
        assert_eq!(pair(&raw, 1, &vi), ("A. B. C.".into(), "a. b. c.".into()));
        // Another count of sentences: the whole other paragraph.
        assert_eq!(pair(&raw, 0, &list(&["x", "y"])).1, "x y");
        assert_eq!(cut("abcdef", 3), "abc…");
    }

    #[test]
    fn selected_words_find_the_entry_by_shown_name_then_original_or_alias() {
        let mut a = wiki_entry("a", "character", "Seol-Hwi", "Tuyết Hui");
        a.aliases = vec!["Seolhwi".into()];
        let all = vec![a, wiki_entry("b", "character", "Gu", "Cừu")];
        assert_eq!(entry_for(&all, "tuyết hui").unwrap().uid, "a");
        assert_eq!(entry_for(&all, "Seolhwi").unwrap().uid, "a");
        assert!(entry_for(&all, "  ").is_none());
    }

    #[test]
    fn the_style_goes_by_kind_and_a_new_name_is_really_new() {
        let all = vec![
            wiki_entry("a", "place", "Hua", "Hoa Sơn"),
            wiki_entry("b", "character", "Hye Un", "Huệ Vân"),
            wiki_entry("c", "character", "Same", "Same"),
        ];
        assert_eq!(
            style_examples(&all, "character", None, 5),
            vec!["Hye Un → Huệ Vân", "Hua → Hoa Sơn"]
        );
        let avoid = list(&["A Lăng"]);
        assert!(not_new("ah ryeong", "Ah Ryeong", "", &avoid));
        assert!(not_new("A Lăng", "x", "", &avoid));
        assert!(not_new("Raw", "x", "raw", &avoid));
        assert!(!not_new("A Linh", "Ah Ryeong", "Ah Ryeong", &avoid));
    }

    #[test]
    fn the_request_tells_the_entry_style_and_passages() {
        let mut e = wiki_entry("a", "character", "Ah Ryeong", "Ah Ryeong");
        e.summaries.insert(WIKI_LANG.into(), "Kiếm khách.".into());
        let found = vec![Passage {
            chapter: 1,
            raw: "Ah Ryeong smiled.".into(),
            translated: "Ah Ryeong cười.".into(),
        }];
        let req = request(
            Some(&e),
            "Ah Ryeong",
            &found,
            &list(&["A Lăng"]),
            &list(&["Hye Un → Huệ Vân"]),
            true,
        );
        assert!(req.contains("Rejected already (give another): A Lăng"));
        assert!(req.contains("Wiki: Kiếm khách."));
        assert!(req.contains("Hye Un → Huệ Vân"));
        assert!(req.contains("(the passage the user selected the words in"));
        assert!(request(None, "x", &[], &[], &[], false).contains("No passage found."));
    }
}
