use super::GlobalVector;
use crate::shared::{cosine_distance, embed, name_phrases, Finder};
use serde::{Deserialize, Serialize};

/// A phrase counts as another spelling of a source closer than this (cosine distance).
const NEAR: f32 = 0.12;
/// Phrases of a text looked up by vector at most.
const FIND_MAX: usize = 64;
/// Rows a part's prompt takes at most.
const PROMPT_MAX: usize = 60;

/// The rows of the global wiki a text names, ready for each part's prompt.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlobalHits {
    vi: bool,
    /// (what finds the row in a part: its source and the text's other spellings, line).
    items: Vec<(Vec<String>, String)>,
}

impl GlobalHits {
    /// The rows `text` names: by exact source first, then by vector for a capitalised
    /// phrase spelled another way ("WUDANG Sect" for "Wudang Sect").
    pub fn find(rows: &[GlobalVector], text: &str, vi: bool) -> Self {
        if rows.is_empty() {
            return Self { vi, items: vec![] };
        }
        let finder = Finder::new(
            &rows
                .iter()
                .map(|r| vec![r.source.as_str()])
                .collect::<Vec<_>>(),
        );
        let exact: Vec<bool> = finder.hits(text).into_iter().map(|h| h > 0).collect();
        let spelled = spellings(rows, text);
        let items = rows
            .iter()
            .zip(exact.iter().zip(spelled))
            .filter(|(_, (exact, spelled))| **exact || !spelled.is_empty())
            .map(|(r, (_, spelled))| item(r, spelled))
            .collect();
        Self { vi, items }
    }

    /// The (source, dest) pairs found, for leaving the shared terms that say otherwise
    /// out.
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.items
            .iter()
            .filter_map(|(terms, line)| {
                let dest = line.split(" → ").nth(1)?.split(" (").next()?;
                Some((terms.first()?.clone(), dest.trim().to_string()))
            })
            .collect()
    }

    /// The global wiki part of the prompt for one part: only the rows it names.
    pub fn prompt(&self, part: &str) -> String {
        if self.items.is_empty() {
            return String::new();
        }
        let finder = Finder::new(
            &self
                .items
                .iter()
                .map(|(t, _)| t.clone())
                .collect::<Vec<_>>(),
        );
        let lines: Vec<&str> = finder
            .hits(part)
            .into_iter()
            .zip(&self.items)
            .filter(|(h, _)| *h > 0)
            .map(|(_, (_, l))| l.as_str())
            .take(PROMPT_MAX)
            .collect();
        if lines.is_empty() {
            return String::new();
        }
        let mut s = String::from(if self.vi {
            "\nWIKI CHUNG của người dùng (tên gốc → cách viết trong bản dịch, loại: ghi chú). Chỗ nào văn bản viết đúng tên gốc đó thì viết đúng như vậy; dòng này thắng mọi danh sách khác:\n"
        } else {
            "\nThe user's global wiki (source → as this translation writes it, type: note). Where the text writes one of these sources, write it this way; these lines win over any other list:\n"
        });
        for l in lines {
            s.push_str(l);
        }
        s
    }
}

/// For each row, the phrases of `text` that spell its source another way.
fn spellings(rows: &[GlobalVector], text: &str) -> Vec<Vec<String>> {
    let words = |s: &str| {
        s.split(|c: char| c.is_whitespace() || c == '-')
            .filter(|w| !w.is_empty())
            .count()
    };
    let mut spelled: Vec<Vec<String>> = vec![Vec::new(); rows.len()];
    for p in name_phrases(text)
        .into_iter()
        .filter(|p| p.chars().count() >= 3)
        .take(FIND_MAX)
    {
        if rows.iter().any(|r| r.source.contains(p.as_str())) {
            continue;
        }
        let v = embed(&p);
        let best = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| words(&r.source) == words(&p))
            .map(|(i, r)| (i, cosine_distance(&r.vector, &v)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, d)) = best {
            if d < NEAR && !spelled[i].contains(&p) {
                spelled[i].push(p);
            }
        }
    }
    spelled
}

/// The prompt line of a row and what finds it in a part.
fn item(r: &GlobalVector, spelled: Vec<String>) -> (Vec<String>, String) {
    let shown = match spelled.is_empty() {
        true => r.source.clone(),
        false => format!("{} / {}", r.source, spelled.join(" / ")),
    };
    let mut line = format!("- {shown} → {} ({})", r.dest, r.kind);
    if !r.extra_info.is_empty() {
        line.push_str(&format!(": {}", r.extra_info));
    }
    line.push('\n');
    let terms = std::iter::once(r.source.clone()).chain(spelled).collect();
    (terms, line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(source: &str, dest: &str) -> GlobalVector {
        GlobalVector {
            source: source.into(),
            dest: dest.into(),
            kind: "faction".into(),
            extra_info: "Một môn phái lớn.".into(),
            vector: embed(source),
        }
    }

    #[test]
    fn finds_exact_sources_and_other_spellings() {
        let rows = [row("Wudang Sect", "Phái Võ Đang")];
        let h = GlobalHits::find(&rows, "He left for the Wudang Sect at dawn.", true);
        let p = h.prompt("He left for the Wudang Sect at dawn.");
        assert!(
            p.contains("- Wudang Sect → Phái Võ Đang (faction): Một môn phái lớn.\n"),
            "{p}"
        );
        assert!(p.starts_with("\nWIKI CHUNG"));
        assert_eq!(h.prompt("Nothing here."), "");
        assert_eq!(
            h.pairs(),
            vec![("Wudang Sect".into(), "Phái Võ Đang".into())]
        );

        let h = GlobalHits::find(&rows, "He left for the WUDANG Sect.", true);
        let p = h.prompt("the WUDANG Sect");
        assert!(
            p.contains("Wudang Sect / WUDANG Sect → Phái Võ Đang"),
            "{p}"
        );
    }

    #[test]
    fn nothing_named_gives_an_empty_prompt() {
        let rows = [row("Wudang Sect", "Phái Võ Đang")];
        let h = GlobalHits::find(&rows, "A quiet morning.", false);
        assert_eq!(h.prompt("A quiet morning."), "");
        assert_eq!(GlobalHits::find(&[], "x", false).prompt("x"), "");
    }
}
