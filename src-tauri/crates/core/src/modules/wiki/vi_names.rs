use super::name_rules::{name_piece, name_words};
use super::relation_kind::english_rel;
use super::{WikiEntry, WIKI_LANG};
use crate::shared::replace_words;

/// `text` with the entries' original names written as the wiki's Vietnamese ones ("Seol-Hwi"
/// → "Tuyết Huy"): a note or description the AI wrote with names left untranslated.
/// Pieces of names and one-letter names are left alone.
pub fn names_in_vi(all: &[WikiEntry], text: &str) -> String {
    let mut rules: Vec<(&str, &str)> = Vec::new();
    for e in all {
        let Some(vi) = e
            .names
            .get(WIKI_LANG)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let full = [e.name.as_str(), vi];
        for raw in std::iter::once(&e.name).chain(e.aliases.iter()) {
            let raw = raw.trim();
            // Only names in another script than Vietnamese's own words ("Seol-Hwi", "Ah
            // Ryeong", "林动"), never a Vietnamese nickname.
            let foreign = english_rel(raw)
                || !raw
                    .chars()
                    .any(|c| c.is_ascii_alphabetic() || is_vi_letter(c));
            // One short Latin word ("Tang", "Lan") may be a Vietnamese word too.
            let short_word =
                english_rel(raw) && name_words(raw).len() == 1 && raw.chars().count() < 4;
            if short_word
                || raw.chars().count() < 2
                || raw == vi
                || !foreign
                || name_piece(raw, full)
                || vi.contains(raw)
            {
                continue;
            }
            rules.push((raw, vi));
        }
    }
    rules.sort_by_key(|(f, _)| std::cmp::Reverse(f.chars().count()));
    let mut out = text.to_string();
    for (f, to) in rules {
        if let Some(t) = replace_words(&out, f, to) {
            out = t;
        }
    }
    out
}

/// A letter of Vietnamese beyond plain ASCII (ă, ơ, đ, ế…).
fn is_vi_letter(c: char) -> bool {
    ('\u{00C0}'..='\u{024F}').contains(&c) || ('\u{1E00}'..='\u{1EFF}').contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn entry(name: &str, vi: &str) -> WikiEntry {
        WikiEntry {
            name: name.into(),
            names: BTreeMap::from([(WIKI_LANG.to_string(), vi.to_string())]),
            ..Default::default()
        }
    }

    #[test]
    fn writes_foreign_names_the_wiki_way() {
        let all = [entry("Seol-Hwi", "Tuyết Huy"), entry("Lan", "Lan Hoa")];
        assert_eq!(names_in_vi(&all, "Seol-Hwi gặp Lan."), "Tuyết Huy gặp Lan.");
    }
}
