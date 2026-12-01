use super::super::learn_input::CONTEXT_ENTRIES;
use super::super::prompt_lines::{entry_line, rel_words};
use super::{WikiEntry, WikiRelation};
use crate::shared::{cosine_distance, embed, head, name_phrases, Finder};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Phrases of a text looked up by vector at most.
const FIND_MAX: usize = 64;
/// Entries a chapter's recall keeps (each part then takes up to `CONTEXT_ENTRIES`).
const RECALL_ENTRIES: usize = 300;
/// A phrase counts as another spelling of an entry's own name when their vectors are
/// closer than this: the same name, not a near one ("Tuyết Hui" is not "Tuyết Huy").
const RECALL_NEAR: f32 = 0.12;

/// The proper nouns a chapter names, with what the wiki knows of them, found before it
/// is translated: by an entry's own name, written exactly or (vector search) another
/// spelling of it very close to it. Aliases and merely near names are left out. Each
/// part of the chapter then gets only the names it has (`prompt`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WikiRecall {
    vi: bool,
    items: Vec<Recalled>,
    /// From uid, to uid, the line.
    rels: Vec<(String, String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Recalled {
    uid: String,
    /// What finds the entry in a text: its own name and its translated name.
    terms: Vec<String>,
    line: String,
    /// Its name in the translation's language, to tell apart two entries that share it.
    #[serde(default)]
    translated: String,
}

impl WikiRecall {
    /// What the live `entries` (and their `relations`) tell of the proper nouns `text`
    /// names, for a translation into `lang`.
    pub fn find(entries: &[WikiEntry], relations: &[WikiRelation], text: &str, lang: &str) -> Self {
        let vi = lang == "vi";
        let exact = exact_names(entries, lang, text);
        // An alias ("the old man", "Sư phụ", a nickname) stands for anyone, and would make
        // the translation write this entry's name where the text has none: only the
        // entries the text names by their own name come in.
        let mut order: Vec<&str> = Vec::new();
        for (_, _, uid) in &exact {
            if !order.contains(uid) {
                order.push(uid);
            }
        }
        // Then a proper noun written another way than the wiki has it ("Seol Hwi" for
        // "Seol-Hwi"), next to an entry's own name only, and only very close.
        let mut spelled: HashMap<&str, Vec<String>> = HashMap::new();
        for (phrase, uid) in own_near(entries, text, &exact) {
            if !order.contains(&uid) {
                order.push(uid);
            }
            spelled.entry(uid).or_default().push(phrase);
        }
        order.truncate(RECALL_ENTRIES);
        let by_uid: HashMap<&str, &WikiEntry> =
            entries.iter().map(|e| (e.uid.as_str(), e)).collect();
        let mut items = Vec::new();
        let mut picked: BTreeMap<&str, &WikiEntry> = BTreeMap::new();
        for uid in order {
            let Some(e) = by_uid.get(uid) else { continue };
            items.push(recalled(
                e,
                spelled.remove(uid).unwrap_or_default(),
                lang,
                vi,
            ));
            picked.insert(uid, e);
        }
        let rels = relations
            .iter()
            .filter_map(|r| {
                let a = picked.get(r.from_uid.as_str())?;
                let b = picked.get(r.to_uid.as_str())?;
                Some((
                    r.from_uid.clone(),
                    r.to_uid.clone(),
                    relation_line(r, a, b, lang, vi),
                ))
            })
            .collect();
        Self { vi, items, rels }
    }

    /// This recall with what `base` found that it did not: a part's own recall, made
    /// just before it is sent so it has the names earlier parts put in the wiki, with
    /// the near names the chapter's recall found.
    pub fn with(mut self, base: &WikiRecall) -> WikiRecall {
        for i in &base.items {
            if !self.items.iter().any(|m| m.uid == i.uid) {
                self.items.push(i.clone());
            }
        }
        for r in &base.rels {
            if !self.rels.iter().any(|m| m.0 == r.0 && m.1 == r.1) {
                self.rels.push(r.clone());
            }
        }
        self
    }

    /// The names part of the prompt for one part of the chapter: only the entries the
    /// part names, the most mentioned first, and the relationships between them.
    pub fn prompt(&self, text: &str) -> String {
        if self.items.is_empty() {
            return String::new();
        }
        let finder = Finder::new(
            &self
                .items
                .iter()
                .map(|i| i.terms.clone())
                .collect::<Vec<_>>(),
        );
        let mut hits: Vec<(usize, &Recalled)> = finder
            .hits(text)
            .into_iter()
            .zip(&self.items)
            .filter(|(h, _)| *h > 0)
            .collect();
        if hits.is_empty() {
            return String::new();
        }
        hits.sort_by_key(|(h, _)| std::cmp::Reverse(*h));
        hits.truncate(CONTEXT_ENTRIES);
        let mut s = String::from(if self.vi {
            "\nDANH SÁCH TÊN RIÊNG trong đoạn này (tên gốc → tên viết trong bản tiếng Việt, loại). Chỗ nào văn bản viết đúng tên gốc thì viết tên tiếng Việt đúng như vậy. Đây không phải danh sách từ cần thay: không đưa tên riêng vào chỗ văn bản không viết tên; biệt danh, danh xưng và cách gọi chung (ông lão, sư phụ, cô gái…) dịch theo nghĩa thường, không đổi thành tên. Mã #… cuối dòng là mã của mục, ghi vào trường id khi ghi wiki về đúng mục đó:\n"
        } else {
            "\nProper nouns in this text (original → as this translation writes it, kind). Where the text writes one of these names exactly, write it this way. This is not a list of words to replace: never put a name where the text has none; nicknames, titles and ways of calling someone (the old man, master, the girl…) are translated with their ordinary meaning, never turned into a name. The #… code at the end of a line is the entry's id, for the id field when recording facts about that very entry:\n"
        });
        for (_, i) in &hits {
            s.push_str(&i.line);
        }
        s.push_str(&shared_names(&hits, self.vi));
        let here = |uid: &str| hits.iter().any(|(_, i)| i.uid == uid);
        let rels: Vec<&str> = self
            .rels
            .iter()
            .filter(|(a, b, _)| here(a) && here(b))
            .map(|(_, _, l)| l.as_str())
            .take(CONTEXT_ENTRIES)
            .collect();
        if !rels.is_empty() {
            s.push_str(if self.vi {
                "Quan hệ:\n"
            } else {
                "Relationships:\n"
            });
            s.extend(rels);
        }
        s
    }
}

/// A warning for the entries of a part that share one translated name ("林东" and "林冬",
/// both "Lâm Đông"): two people, never written as one. Empty when none do.
fn shared_names(hits: &[(usize, &Recalled)], vi: bool) -> String {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for (_, i) in hits {
        let t = i.translated.trim();
        if t.is_empty() {
            continue;
        }
        let raw = i.terms.first().map(String::as_str).unwrap_or_default();
        match groups
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(t))
        {
            Some((_, raws)) => raws.push(raw),
            None => groups.push((t, vec![raw])),
        }
    }
    groups
        .into_iter()
        .filter(|(_, raws)| raws.len() > 1)
        .map(|(name, raws)| match vi {
            true => format!(
                "Lưu ý: {} là những nhân vật/mục khác nhau dù cùng viết là \"{name}\"; viết mỗi chỗ theo đúng tên gốc ở đó, khi cùng xuất hiện thì thêm chi tiết để người đọc phân biệt, không gộp làm một.\n",
                raws.join(", ")
            ),
            false => format!(
                "Note: {} are different entries though all are written \"{name}\"; follow the original name at each place, and when they meet add a detail so the reader can tell them apart, never make them one.\n",
                raws.join(", ")
            ),
        })
        .collect()
}

/// The names and aliases of the entries `text` has as whole words, the most mentioned
/// first: (raw, translated, entry uid).
fn exact_names<'a>(
    entries: &'a [WikiEntry],
    lang: &str,
    text: &str,
) -> Vec<(&'a str, &'a str, &'a str)> {
    let all: Vec<(&str, &str, &str)> = entries
        .iter()
        .flat_map(|e| {
            let translated = e.names.get(lang).map(String::as_str).unwrap_or("");
            std::iter::once(&e.name)
                .chain(&e.aliases)
                .map(move |raw| (raw.as_str(), translated, e.uid.as_str()))
        })
        .collect();
    let finder = Finder::new(&all.iter().map(|n| vec![n.0]).collect::<Vec<_>>());
    let mut found: Vec<(usize, (&str, &str, &str))> = finder
        .hits(text)
        .into_iter()
        .zip(all)
        .filter(|(hits, _)| *hits > 0)
        .collect();
    found.sort_by_key(|(hits, _)| std::cmp::Reverse(*hits));
    found.into_iter().map(|(_, n)| n).collect()
}

/// The phrases of `text` that may be proper nouns, not found exactly, each with the
/// entry whose own name (not an alias) is nearest by vector, when closer than
/// `RECALL_NEAR` and of the same number of words: (phrase, entry uid).
fn own_near<'a>(
    entries: &'a [WikiEntry],
    text: &str,
    exact: &[(&str, &str, &str)],
) -> Vec<(String, &'a str)> {
    let known = |p: &str| {
        exact
            .iter()
            .any(|(raw, translated, _)| raw.contains(p) || p.contains(raw) || *translated == p)
    };
    let phrases: Vec<String> = name_phrases(text)
        .into_iter()
        .filter(|p| p.chars().count() >= 3 && !known(p))
        .take(FIND_MAX)
        .collect();
    if phrases.is_empty() {
        return Vec::new();
    }
    let words = |s: &str| {
        s.split(|c: char| c.is_whitespace() || c == '-')
            .filter(|w| !w.is_empty())
            .count()
    };
    let own: Vec<(&WikiEntry, Vec<f32>)> = entries.iter().map(|e| (e, embed(&e.name))).collect();
    let mut out: Vec<(String, &str)> = Vec::new();
    for p in phrases {
        let v = embed(&p);
        let best = own
            .iter()
            .filter(|(e, _)| words(&e.name) == words(&p))
            .map(|(e, rv)| (e.uid.as_str(), cosine_distance(&v, rv)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((uid, d)) = best {
            if d < RECALL_NEAR && !out.iter().any(|(q, _)| q.contains(p.as_str())) {
                out.push((p, uid));
            }
        }
    }
    out
}

/// An entry's line, with the text's other spellings of its name.
fn recalled(e: &WikiEntry, other: Vec<String>, lang: &str, vi: bool) -> Recalled {
    let translated = e.names.get(lang).map(String::as_str).unwrap_or("");
    let raw = match other.is_empty() {
        true => e.name.clone(),
        false => format!("{} / {}", e.name, other.join(" / ")),
    };
    let shown = match translated.is_empty() {
        true => raw,
        false => format!("{raw} → {translated}"),
    };
    let mut terms: Vec<String> = std::iter::once(e.name.clone())
        .chain(other)
        .chain((!translated.is_empty()).then(|| translated.to_string()))
        .filter(|t| !t.trim().is_empty())
        .collect();
    terms.dedup();
    Recalled {
        uid: e.uid.clone(),
        terms,
        line: format!("{} #{}\n", entry_line(e, &shown, vi), e.short_id()),
        translated: translated.to_string(),
    }
}

fn relation_line(r: &WikiRelation, a: &WikiEntry, b: &WikiEntry, lang: &str, vi: bool) -> String {
    let name = |e: &WikiEntry| {
        e.names
            .get(lang)
            .filter(|n| vi && !n.is_empty())
            .cloned()
            .unwrap_or_else(|| e.name.clone())
    };
    let mut line = match vi {
        true => format!("- {} {} {}", name(a), rel_words(r, lang), name(b)),
        false => format!("- {} — {} — {}", a.name, rel_words(r, lang), b.name),
    };
    if !r.note.trim().is_empty() {
        line.push_str(&format!(" ({})", head(r.note.trim(), 160)));
    }
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(uid: &str, kind: &str, name: &str, vi: &str, aliases: &[&str]) -> WikiEntry {
        WikiEntry {
            uid: uid.into(),
            kind: kind.into(),
            name: name.into(),
            names: [("vi".to_string(), vi.to_string())]
                .into_iter()
                .filter(|(_, v)| !v.is_empty())
                .collect(),
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
            ..Default::default()
        }
    }

    fn enemy(from: &str, to: &str) -> WikiRelation {
        WikiRelation {
            uid: "r".into(),
            from_uid: from.into(),
            to_uid: to.into(),
            kind: "kẻ thù của".into(),
            labels: [("vi".to_string(), "là kẻ thù của".to_string())].into(),
            note: "Tranh ngôi gia chủ.".into(),
            first_chapter: None,
            first_chapter_shown: None,
        }
    }

    #[test]
    fn names_and_relations_of_the_entries_a_text_names() {
        let mut a = entry("a", "character", "林动", "Lâm Động", &["动少"]);
        a.summaries.insert("vi".into(), "Nhân vật chính.".into());
        let entries = [
            a,
            entry("b", "character", "林琅天", "", &[]),
            entry("c", "place", "炎城", "", &[]),
        ];
        let rels = [enemy("b", "a")];
        let text = "林动 看着 林琅天。";
        let ctx = WikiRecall::find(&entries, &rels, text, "vi").prompt(text);
        // Names only, no descriptions: raw → translated (kind).
        assert!(ctx.contains("- 林动 → Lâm Động (nhân vật) #a\n"), "{ctx}");
        assert!(!ctx.contains("Nhân vật chính"));
        assert!(
            ctx.contains("林琅天 là kẻ thù của Lâm Động (Tranh ngôi gia chủ.)"),
            "{ctx}"
        );
        assert!(!ctx.contains("炎城"));
        let none = WikiRecall::find(&entries, &rels, "nothing here", "vi");
        assert_eq!(none.prompt("nothing here"), "");
    }

    #[test]
    fn only_an_entry_s_exact_name_brings_it_into_the_prompt() {
        let entries = [entry(
            "a",
            "character",
            "Baek Ho",
            "Bạch Hổ",
            &["Elder Baek", "the old man", "师父"],
        )];
        let ctx = |text: &str| WikiRecall::find(&entries, &[], text, "vi").prompt(text);
        // Another old man, a nickname: the entry stays out.
        assert_eq!(
            ctx("\"Do not trust the old man in the mountains,\" the innkeeper said."),
            ""
        );
        assert_eq!(ctx("他的师父笑了。"), "");
        assert_eq!(ctx("Elder Baek nodded."), "");
        // Its own name written another way is found by vector, and the line says how the
        // text writes it; a merely near name (another letter) is another one.
        assert!(ctx("Baek-ho nodded.").contains("- Baek Ho / Baek-ho → Bạch Hổ (nhân vật) #a\n"));
        assert_eq!(ctx("Baek Hu nodded."), "");
        let named = ctx("Baek Ho nodded at the old man.");
        assert!(named.contains("- Baek Ho → Bạch Hổ (nhân vật) #a\n"));
        assert!(!named.contains("Elder Baek"));
        assert!(named.contains("không đưa tên riêng vào chỗ văn bản không viết tên"));
    }

    #[test]
    fn each_part_gets_only_the_names_it_writes_exactly() {
        let entries = [
            entry("a", "place", "Vương thành", "Vương thành", &[]),
            entry("b", "character", "Lâm Động", "Lâm Động", &["Động thiếu"]),
        ];
        let text = "Lâm Động đi vào Vương Thành.\n\nĐộng thiếu ngồi xuống.";
        let r = WikiRecall::find(&entries, &[], text, "vi");
        let all = r.prompt(text);
        assert!(
            all.contains("- Vương thành / Vương Thành → Vương thành"),
            "{all}"
        );
        assert!(all.contains("- Lâm Động → Lâm Động (nhân vật) #b\n"));
        assert!(!all.contains("Động thiếu"));
        assert_eq!(r.prompt("Động thiếu ngồi xuống."), "");
        assert_eq!(r.prompt("Không ai cả."), "");
    }

    #[test]
    fn entries_sharing_a_translated_name_are_told_apart() {
        let entries = [
            entry("a", "character", "林东", "Lâm Đông", &[]),
            entry("b", "character", "林冬", "Lâm Đông", &[]),
            entry("c", "character", "林动", "Lâm Động", &[]),
        ];
        let text = "林东看着林冬，林动笑了。";
        let ctx = WikiRecall::find(&entries, &[], text, "vi").prompt(text);
        assert!(
            ctx.contains(
                "Lưu ý: 林东, 林冬 là những nhân vật/mục khác nhau dù cùng viết là \"Lâm Đông\""
            ),
            "{ctx}"
        );
        assert!(!ctx.contains("林动, "));
        // Only one of them in the part: nothing to tell apart.
        let one = WikiRecall::find(&entries, &[], "林东走了。", "vi").prompt("林东走了。");
        assert!(!one.contains("Lưu ý"), "{one}");
    }

    #[test]
    fn with_adds_what_the_chapter_found() {
        let entries = [entry("a", "character", "林动", "Lâm Động", &[])];
        let chapter = WikiRecall::find(&entries, &[], "林动", "vi");
        let part = WikiRecall::find(&[], &[], "林动", "vi").with(&chapter);
        assert!(part.prompt("林动").contains("Lâm Động"));
    }
}
