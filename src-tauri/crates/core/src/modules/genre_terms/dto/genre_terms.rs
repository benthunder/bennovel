use super::super::prompts;
use super::super::scan::{shares_word, whole_word};
use super::OrgKind;
use crate::shared::{cosine_distance, embed, fold, name_phrases};
use aho_corasick::{AhoCorasick, MatchKind};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Terms put in one part's prompt at most.
const MAX_PER_PART: usize = 60;
/// Phrases of a chapter looked up by vector at most.
const NEAR_MAX: usize = 200;
/// A phrase is a term when closer than this (cosine distance)…
const NEAR: f32 = 0.2;
/// …or closer than this and sharing a word with it.
const FIND: f32 = 0.4;

/// A genre's terms for one target language, found in a part's text.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GenreTerms {
    lang: String,
    /// (term as the source writes it, the name to use).
    entries: Vec<(String, String)>,
    /// Put in every part's prompt.
    rules: String,
    /// The kinds of organisation, put in the prompt of a part that names one.
    #[serde(default)]
    suffix_head: String,
    #[serde(default)]
    suffixes: Vec<OrgKind>,
    #[serde(skip)]
    matcher: OnceLock<Option<AhoCorasick>>,
}

impl GenreTerms {
    /// Terms into `lang` with no rules (a book without the store).
    pub fn new(lang: &str, entries: Vec<(String, String)>) -> Self {
        Self {
            lang: lang.to_string(),
            entries,
            ..Default::default()
        }
    }

    /// With the rules every part gets, and the organisation kinds a part may name.
    pub fn with_rules(mut self, rules: &str, suffix_head: &str, suffixes: Vec<OrgKind>) -> Self {
        self.rules = rules.to_string();
        self.suffix_head = suffix_head.to_string();
        self.suffixes = suffixes;
        self
    }

    /// Drops the terms a book's own glossary already names: the book's word wins.
    pub fn without(mut self, book: &[(String, String)]) -> Self {
        let keys: HashSet<String> = book.iter().map(|(k, _)| k.to_lowercase()).collect();
        self.entries
            .retain(|(t, _)| !keys.contains(&t.to_lowercase()));
        self.matcher = OnceLock::new();
        self
    }

    fn matcher(&self) -> Option<&AhoCorasick> {
        self.matcher
            .get_or_init(|| {
                AhoCorasick::builder()
                    .match_kind(MatchKind::Standard)
                    .build(self.entries.iter().map(|(t, _)| t.to_lowercase()))
                    .ok()
            })
            .as_ref()
    }

    /// The terms `text` names, in the order they first appear. A term in a script with
    /// spaces between words ("Võ Đang tông", "Sichuan") must stand as whole words; a
    /// Chinese, Japanese or Korean one may sit anywhere. A term found inside a longer
    /// one ("武当" in "武当派") is left out.
    pub fn found(&self, text: &str) -> Vec<(&str, &str)> {
        let Some(ac) = self.matcher() else {
            return Vec::new();
        };
        let hay = text.to_lowercase();
        let mut hits: Vec<(usize, usize, usize)> = ac
            .find_overlapping_iter(&hay)
            .filter(|m| whole_word(&hay, m.start(), m.end()))
            .map(|m| (m.start(), m.end(), m.pattern().as_usize()))
            .collect();
        // Longest first at each place, then drop what a longer hit covers.
        hits.sort_by_key(|&(s, e, _)| (s, std::cmp::Reverse(e)));
        let mut out: Vec<(&str, &str)> = Vec::new();
        let mut seen = HashSet::new();
        let mut covered_to = 0;
        for (s, e, p) in hits {
            if e <= covered_to && s < covered_to {
                continue;
            }
            covered_to = covered_to.max(e);
            if seen.insert(p) {
                let (t, v) = &self.entries[p];
                out.push((t.as_str(), v.as_str()));
            }
        }
        out
    }

    /// The phrases of `text` that may be other spellings of a term: two words or more,
    /// not already a term, a part of one the text has, or (a part of) a name to use (one
    /// word alone, "Hắn", "Bang", is too often not a name). Longest first.
    pub fn near_phrases(&self, text: &str) -> Vec<String> {
        let exact: Vec<String> = self
            .found(text)
            .iter()
            .map(|(t, _)| t.to_lowercase())
            .collect();
        let values: Vec<String> = self.entries.iter().map(|(_, v)| fold(v)).collect();
        let mut phrases: Vec<String> = name_phrases(text)
            .into_iter()
            .filter(|p| p.split_whitespace().count() >= 2)
            .filter(|p| self.found(p).is_empty())
            .filter(|p| !exact.iter().any(|t| t.contains(&p.to_lowercase())))
            .filter(|p| {
                let f = fold(p);
                !values.iter().any(|v| v.contains(&f))
            })
            .take(NEAR_MAX)
            .collect();
        phrases.sort_by_key(|p| std::cmp::Reverse(p.split_whitespace().count()));
        phrases
    }

    /// Adds the `phrases` close to a term (by the terms' `vectors`) as spellings of that
    /// term, so the parts that have them get the term. Returns the spellings added.
    pub fn add_near(&mut self, phrases: &[String], vectors: &HashMap<String, Vec<f32>>) -> usize {
        let table: Vec<(usize, &Vec<f32>)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, (t, _))| vectors.get(t).map(|v| (i, v)))
            .collect();
        let mut added = 0;
        let mut taken: Vec<String> = Vec::new();
        for p in phrases {
            if taken.iter().any(|t| t.contains(&p.to_lowercase())) {
                continue;
            }
            let v = embed(p);
            let best = table
                .iter()
                .map(|(i, t)| (*i, cosine_distance(&v, t)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((i, d)) = best else { continue };
            let (term, value) = self.entries[i].clone();
            let close = d < NEAR || (d < FIND && (shares_word(p, &term) || shares_word(p, &value)));
            let known = self
                .entries
                .iter()
                .any(|(t, _)| t.to_lowercase() == p.to_lowercase());
            if close && !known {
                self.entries.push((p.clone(), value));
                taken.push(p.to_lowercase());
                added += 1;
            }
        }
        if added > 0 {
            self.matcher = OnceLock::new();
        }
        added
    }

    /// The part of a part's prompt: the rules, then the terms it names.
    pub fn prompt(&self, part: &str) -> String {
        let found: Vec<(&str, &str)> = self.found(part).into_iter().take(MAX_PER_PART).collect();
        let mut s = self.rules.clone();
        let kinds: Vec<&OrgKind> = self.suffixes.iter().filter(|k| k.named_in(part)).collect();
        if !kinds.is_empty() {
            s.push_str(&self.suffix_head);
            for k in kinds {
                s.push_str(k.line());
            }
        }
        if found.is_empty() {
            return s;
        }
        s.push_str(prompts::terms_head(&self.lang));
        for (t, v) in found {
            s.push_str(&format!("- {t} → {v}\n"));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(entries: &[(&str, &str)]) -> GenreTerms {
        GenreTerms::new(
            "vi",
            entries
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        )
    }

    #[test]
    fn a_spaced_term_must_be_whole_words() {
        let t = terms(&[("Hoa Sơn tông", "Hoa Sơn phái")]);
        assert!(t.found("Hoa Sơn tôngx").is_empty());
        assert!(t.found("xHoa Sơn tông").is_empty());
        assert_eq!(t.found("(hoa sơn tông)").len(), 1);
    }

    #[test]
    fn a_longer_term_hides_the_one_inside_it() {
        let t = terms(&[
            ("武当", "Võ Đang"),
            ("武当派", "Võ Đang phái"),
            ("师兄", "sư huynh"),
        ]);
        assert_eq!(
            t.found("武当派 师兄"),
            vec![("武当派", "Võ Đang phái"), ("师兄", "sư huynh")]
        );
    }

    #[test]
    fn the_book_s_glossary_wins() {
        let t = terms(&[("少林寺", "Thiếu Lâm Tự")]);
        let mine = t.without(&[("少林寺".into(), "Chùa Thiếu Lâm".into())]);
        assert!(mine.found("少林寺").is_empty());
    }

    #[test]
    fn the_prompt_has_the_rules_the_kinds_and_the_terms_named() {
        let kind = OrgKind::from_row(
            &["phái", "Sect", "派", "파", "派", "m"].map(String::from),
            "vi",
        );
        let t =
            terms(&[("Võ Đang tông", "Võ Đang phái")]).with_rules("RULES\n", "HEAD\n", vec![kind]);
        let p = t.prompt("Người của Võ Đang tông và 武当派 tới.");
        assert!(p.starts_with("RULES\nHEAD\n- 派 / 파 → phái: m\n"), "{p}");
        assert!(p.ends_with("- Võ Đang tông → Võ Đang phái\n"), "{p}");
        assert_eq!(t.prompt("Hắn rút kiếm."), "RULES\n");
    }

    #[test]
    fn a_close_phrase_becomes_a_spelling_of_a_term() {
        let mut t = terms(&[
            ("Võ Đang tông", "Võ Đang phái"),
            ("Nga Mi tông", "Nga Mi phái"),
        ]);
        let vectors: HashMap<String, Vec<f32>> = ["Võ Đang tông", "Nga Mi tông"]
            .into_iter()
            .map(|s| (s.to_string(), embed(s)))
            .collect();
        let text = "Hắn là đệ tử Vo Dang Tong, từng tới Nga Mi Tong. Võ Đang hôm nay vắng.";
        let phrases = t.near_phrases(text);
        assert_eq!(t.add_near(&phrases, &vectors), 2);
        let found = t.found(text);
        assert!(
            found.contains(&("Vo Dang Tong", "Võ Đang phái")),
            "{found:?}"
        );
        assert!(found.contains(&("Nga Mi Tong", "Nga Mi phái")), "{found:?}");
    }
}
