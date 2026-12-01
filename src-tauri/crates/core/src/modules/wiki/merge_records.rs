//! What the book knows about its entries, written for the smart merge AI.

use super::merge_rules::{key, rule_ok, safe_find};
use super::{WikiEntry, WikiRelation, WIKI_LANG};
use crate::modules::replace_rules::Rule;
use crate::shared::lang_name;
use std::collections::HashMap;

/// A description is cut to this many letters.
const SUMMARY: usize = 300;
/// Relationships told per entry at most.
const RELATIONS: usize = 6;
/// Chapters told per translated spelling at most.
const CHAPTERS: usize = 4;
/// Original names told per translated name at most.
const RAWS: usize = 6;

type Seen = Vec<(String, Vec<i64>)>;

/// The book's live entries with how the chapters wrote them and their relationships.
pub struct MergeRecords {
    pub all: Vec<WikiEntry>,
    /// Original name → (spelling the translation used, chapters).
    found: HashMap<String, Seen>,
    /// A translated name (`key`) → (original names the chapters gave for it, chapters).
    back: HashMap<String, Seen>,
    /// Entry uid → its relationships in words.
    rels: HashMap<String, Vec<String>>,
    /// The book's language, named for the prompt ("Korean"); "Vietnamese" for a convert.
    pub book: String,
}

fn push(list: &mut Seen, name: &str, chapter: i64) {
    match list.iter_mut().find(|(t, _)| t == name) {
        Some((_, ch)) => {
            if !ch.contains(&chapter) {
                ch.push(chapter);
            }
        }
        None => list.push((name.to_string(), vec![chapter])),
    }
}

/// "name (chương 1, 2)", the chapters sorted and cut to `CHAPTERS`.
fn with_chapters(name: &str, chapters: &[i64]) -> String {
    let mut ch = chapters.to_vec();
    ch.sort();
    let list: Vec<String> = ch.iter().take(CHAPTERS).map(i64::to_string).collect();
    format!("{name} (chương {})", list.join(", "))
}

impl MergeRecords {
    /// `found` is (original, translated, chapter) as `found_names` reads it; `book_lang`
    /// is the book's language code.
    pub fn new(
        all: Vec<WikiEntry>,
        found: &[(String, String, i64)],
        relations: &[WikiRelation],
        book_lang: &str,
    ) -> Self {
        let mut by_raw: HashMap<String, Seen> = HashMap::new();
        let mut back: HashMap<String, Seen> = HashMap::new();
        for (raw, tr, chapter) in found {
            push(back.entry(key(tr)).or_default(), raw, *chapter);
            push(by_raw.entry(raw.clone()).or_default(), tr, *chapter);
        }
        let by: HashMap<&str, &WikiEntry> = all.iter().map(|e| (e.uid.as_str(), e)).collect();
        let mut rels: HashMap<String, Vec<String>> = HashMap::new();
        for r in relations {
            let (Some(a), Some(b)) = (by.get(r.from_uid.as_str()), by.get(r.to_uid.as_str()))
            else {
                continue;
            };
            let words = r
                .labels
                .get(WIKI_LANG)
                .cloned()
                .unwrap_or_else(|| r.kind.replace('_', " "));
            rels.entry(a.uid.clone())
                .or_default()
                .push(format!("{words} {}", b.shown()));
            rels.entry(b.uid.clone())
                .or_default()
                .push(format!("{} {words} (mục này)", a.shown()));
        }
        Self {
            book: lang_name(book_lang).to_string(),
            all,
            found: by_raw,
            back,
            rels,
        }
    }

    pub fn get(&self, uid: &str) -> Option<&WikiEntry> {
        self.all.iter().find(|e| e.uid == uid)
    }

    /// The spellings the chapters used for an entry's original names (name and aliases).
    pub fn spellings(&self, e: &WikiEntry) -> Seen {
        let mut out: Seen = Vec::new();
        let raws = std::iter::once(e.name.trim()).chain(e.aliases.iter().map(|a| a.trim()));
        for raw in raws {
            for (tr, ch) in self.found.get(raw).into_iter().flatten() {
                match out.iter_mut().find(|(t, _)| t == tr) {
                    Some((_, c)) => {
                        c.extend(ch.iter().filter(|x| !c.contains(x)).collect::<Vec<_>>())
                    }
                    None => out.push((tr.clone(), ch.clone())),
                }
            }
        }
        out
    }

    /// Whether any translated chapter wrote down names (else nothing can be told unmentioned).
    pub fn any_found(&self) -> bool {
        !self.found.is_empty()
    }

    /// Whether a translated chapter wrote an entry: by its original names, or its
    /// Vietnamese name given for some original.
    pub fn mentioned(&self, e: &WikiEntry) -> bool {
        !self.spellings(e).is_empty() || self.back.contains_key(&key(e.shown()))
    }

    /// One entry's record as the AI reads it, numbered `n`.
    pub fn line(&self, n: usize, e: &WikiEntry) -> String {
        let mut s = format!("[{n}] {} | gốc: {}", e.shown(), e.name.trim());
        if !e.aliases.is_empty() {
            s.push_str(&format!(" | tên khác: {}", e.aliases.join(", ")));
        }
        let told: Vec<String> = self
            .spellings(e)
            .iter()
            .map(|(t, ch)| with_chapters(t, ch))
            .collect();
        if !told.is_empty() {
            s.push_str(&format!(" | các chương đã dịch thành: {}", told.join("; ")));
        }
        let given: Vec<String> = self
            .back
            .get(&key(e.shown()))
            .into_iter()
            .flatten()
            .filter(|(raw, _)| raw.trim() != e.name.trim())
            .take(RAWS)
            .map(|(raw, ch)| with_chapters(raw, ch))
            .collect();
        if !given.is_empty() {
            s.push_str(&format!(
                " | tên gốc các chương ghi cho tên dịch này: {}",
                given.join("; ")
            ));
        }
        let sum = e
            .summaries
            .get(WIKI_LANG)
            .or_else(|| e.summaries.values().next())
            .map(|s| s.trim())
            .unwrap_or("");
        if !sum.is_empty() {
            let cut: String = sum.chars().take(SUMMARY).collect();
            s.push_str(&format!(" | mô tả: {cut}"));
        }
        if let Some(r) = self.rels.get(&e.uid) {
            let r: Vec<&str> = r.iter().take(RELATIONS).map(String::as_str).collect();
            s.push_str(&format!(" | quan hệ: {}", r.join("; ")));
        }
        s
    }

    /// The size of an entry's record, in letters.
    pub fn size(&self, e: &WikiEntry) -> usize {
        self.line(0, e).chars().count() + 1
    }

    /// The names to write over for a group: every name its entries were written with (their
    /// translated names, original names, and the chapters' spellings) → `name`. A name
    /// another entry outside the group still uses, one unsafe as plain text, or a title or
    /// nickname rather than the name misspelt (`rule_ok`) is left out.
    pub fn rules(&self, members: &[&WikiEntry], into: &WikiEntry, name: &str) -> Vec<Rule> {
        let inside: Vec<&str> = members
            .iter()
            .map(|m| m.uid.as_str())
            .chain(std::iter::once(into.uid.as_str()))
            .collect();
        let taken = |f: &str| {
            self.all.iter().any(|o| {
                !inside.contains(&o.uid.as_str()) && (o.shown() == f || o.name.trim() == f)
            })
        };
        let mut finds: Vec<String> = Vec::new();
        for e in members.iter().copied().chain(std::iter::once(into)) {
            let mut mine = vec![e.shown().to_string(), e.name.trim().to_string()];
            mine.extend(self.spellings(e).into_iter().map(|(t, _)| t));
            for f in mine {
                if !finds.contains(&f) {
                    finds.push(f);
                }
            }
        }
        let mut out: Vec<Rule> = finds
            .into_iter()
            .filter(|f| safe_find(f, name) && rule_ok(f, name) && !taken(f))
            .map(|find| Rule {
                find,
                replace: name.to_string(),
            })
            .collect();
        // Longest first, so a name inside a longer one is replaced after it.
        out.sort_by_key(|r| std::cmp::Reverse(r.find.chars().count()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wiki_entry;
    use std::collections::BTreeMap;

    fn entry(uid: &str, raw: &str, vi: &str, summary: &str) -> WikiEntry {
        let mut e = wiki_entry(uid, "character", raw, vi);
        if !summary.is_empty() {
            e.summaries.insert(WIKI_LANG.into(), summary.into());
        }
        e
    }

    fn found(items: &[(&str, &str, i64)]) -> Vec<(String, String, i64)> {
        items
            .iter()
            .map(|(r, t, c)| (r.to_string(), t.to_string(), *c))
            .collect()
    }

    #[test]
    fn a_line_tells_names_spellings_description_and_relations() {
        let a = entry("a", "Seol-Hwi", "Seol-Hwi", "Đệ tử Hoa Sơn.");
        let b = entry("b", "Gu", "Cừu Đại Diễm", "");
        let rel = WikiRelation {
            uid: "r".into(),
            from_uid: "a".into(),
            to_uid: "b".into(),
            kind: "friend_of".into(),
            labels: BTreeMap::new(),
            note: String::new(),
            first_chapter: None,
            first_chapter_shown: None,
        };
        let rec = MergeRecords::new(
            vec![a.clone(), b.clone()],
            &found(&[("Seol-Hwi", "Tuyết Hy", 3), ("Seol-Hwi", "Tuyết Hy", 1)]),
            &[rel],
            "ko",
        );
        assert_eq!(rec.book, "Korean");
        assert_eq!(
            rec.line(1, &a),
            "[1] Seol-Hwi | gốc: Seol-Hwi | các chương đã dịch thành: Tuyết Hy (chương 1, 3) \
             | mô tả: Đệ tử Hoa Sơn. | quan hệ: friend of Cừu Đại Diễm"
        );
        assert!(rec
            .line(2, &b)
            .ends_with("quan hệ: Seol-Hwi friend of (mục này)"));
        assert_eq!(rec.size(&b), rec.line(0, &b).chars().count() + 1);
    }

    #[test]
    fn a_line_tells_other_originals_given_for_its_translated_name() {
        let a = entry("a", "Chích Minh", "Chích Minh", "");
        let rec = MergeRecords::new(
            vec![a.clone()],
            &found(&[
                ("Chích Minh", "Chích Minh", 1),
                ("Cheok Myeong", "Chích Minh", 2),
            ]),
            &[],
            "en",
        );
        assert!(rec
            .line(1, &a)
            .contains("tên gốc các chương ghi cho tên dịch này: Cheok Myeong (chương 2)"));
    }

    #[test]
    fn rules_skip_names_an_outside_entry_uses_and_go_longest_first() {
        let a = entry("a", "Seol-Hwi", "Seol-Hwi", "");
        let b = entry("b", "Seol Hwi", "Tuyết Hui", "");
        let other = entry("c", "Tuyết Hy", "Tuyết Hy", "");
        let rec = MergeRecords::new(
            vec![a.clone(), b.clone(), other],
            &found(&[("Seol-Hwi", "Tuyết Hy", 1)]),
            &[],
            "ko",
        );
        let finds: Vec<String> = rec
            .rules(&[&b], &a, "Tuyết Huy")
            .into_iter()
            .map(|r| r.find)
            .collect();
        assert!(finds.contains(&"Seol-Hwi".to_string()));
        assert!(finds.contains(&"Tuyết Hui".to_string()));
        assert!(!finds.contains(&"Tuyết Hy".to_string()));
        let lens: Vec<usize> = finds.iter().map(|f| f.chars().count()).collect();
        assert!(lens.windows(2).all(|w| w[0] >= w[1]));
    }
}
