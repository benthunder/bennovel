use super::super::scan::{after_a_name, is_cjk, is_hangul};
use serde::{Deserialize, Serialize};

/// A kind of organisation: the endings that mark it in the source (or in a convert
/// or English text) and its line of the prompt.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OrgKind {
    forms: Vec<String>,
    line: String,
}

impl OrgKind {
    /// From an ending row (vi, en, zh, ko, ja, meaning), for a translation into `lang`.
    pub fn from_row(r: &[String; 6], lang: &str) -> Self {
        let parts = |c: &str| -> Vec<String> {
            c.split('|')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut from: Vec<String> = Vec::new();
        for p in [&r[2], &r[3], &r[4]].into_iter().flat_map(|c| parts(c)) {
            if !from.contains(&p) {
                from.push(p);
            }
        }
        let line = match lang {
            "vi" => format!("- {} → {}: {}\n", from.join(" / "), r[0], r[5]),
            _ => format!("- {} → {}\n", from.join(" / "), r[1].replace('|', " / ")),
        };
        let forms = from
            .into_iter()
            .chain(parts(&r[0]))
            .chain(parts(&r[1]))
            .collect();
        Self { forms, line }
    }

    pub fn line(&self) -> &str {
        &self.line
    }

    /// Whether `text` names an organisation of this kind: the ending closes a longer
    /// Chinese or Japanese word (武当派), a Korean word of three syllables or more
    /// (화산파, not 질문 or 학교), or follows a capitalised word in a spaced script
    /// (Wudang Sect, Võ Đang phái). A bare 派, "sect" or "phái" is not a name.
    pub fn named_in(&self, text: &str) -> bool {
        self.forms.iter().any(|f| {
            let Some(first) = f.chars().next() else {
                return false;
            };
            if !is_cjk(first) {
                return after_a_name(text, f);
            }
            let need = if is_hangul(first) { 2 } else { 1 };
            text.match_indices(f.as_str())
                .any(|(i, _)| text[..i].chars().rev().take_while(|&c| is_cjk(c)).count() >= need)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sect() -> [String; 6] {
        ["phái", "Sect", "派", "파", "派", "một môn phái"].map(String::from)
    }

    #[test]
    fn a_kind_is_named_by_an_ending_after_a_name() {
        let k = OrgKind::from_row(&sect(), "vi");
        assert_eq!(k.line(), "- 派 / 파 → phái: một môn phái\n");
        assert!(k.named_in("武当派弟子"));
        assert!(k.named_in("화산파의 검수"));
        assert!(k.named_in("the Wudang Sect"));
        assert!(!k.named_in("派"));
        assert!(!k.named_in("그는 질문을 했다. 학교 앞 상점."));
        assert!(!k.named_in("the sect"));
        assert_eq!(
            OrgKind::from_row(&sect(), "en").line(),
            "- 派 / 파 → Sect\n"
        );
    }
}
