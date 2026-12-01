use super::WikiMeta;
use serde::Serialize;
use std::collections::BTreeMap;

/// The key of a description in the book's own language.
pub const RAW: &str = "raw";
/// The one language the wiki is written in: names, descriptions, relations and notes
/// are Vietnamese, whatever language a chapter is translated into. The original name
/// (`name`, `aliases`) stays as the text writes it, for finding it in the raw text.
pub const WIKI_LANG: &str = "vi";
/// Characters of a uid shown to the AI as an entry's id (`short_id`).
pub const SHORT_ID: usize = 8;

/// One thing the wiki knows: a character, place, faction, item, level, skill or term.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WikiEntry {
    pub uid: String,
    pub kind: String,
    /// As written in the original text.
    pub name: String,
    /// The name to use per language.
    pub names: BTreeMap<String, String>,
    pub aliases: Vec<String>,
    /// Words the user unlinked from it: never its alias again, never marked as it.
    pub blocked: Vec<String>,
    /// The description per language; `RAW` in the book's own language.
    pub summaries: BTreeMap<String, String>,
    /// A level's place in its ladder, lowest first.
    pub rank: Option<i64>,
    pub meta: WikiMeta,
    /// The chapter it was first met in, in reading order from 1.
    pub first_chapter: Option<i64>,
    /// That chapter's own number as the book shows it ("Chương 629"), when it has one.
    pub first_chapter_shown: Option<f64>,
    /// "ai" or "user" (edited by the user).
    pub source: String,
    pub updated_at: i64,
}

impl WikiEntry {
    /// The description in `lang`, else the raw one, else any.
    pub fn summary_in(&self, lang: &str) -> &str {
        self.summaries
            .get(lang)
            .or_else(|| self.summaries.get(RAW))
            .or_else(|| self.summaries.values().next())
            .map(String::as_str)
            .unwrap_or("")
    }

    /// A short id for prompts: the start of its uid, which the AI hands back as `id`.
    pub fn short_id(&self) -> &str {
        let end = self
            .uid
            .char_indices()
            .nth(SHORT_ID)
            .map_or(self.uid.len(), |(i, _)| i);
        &self.uid[..end]
    }

    /// The name the wiki shows: the Vietnamese one, else the original.
    pub fn shown(&self) -> &str {
        self.names
            .get(WIKI_LANG)
            .map(|n| n.trim())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| self.name.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(summaries: &[(&str, &str)]) -> WikiEntry {
        WikiEntry {
            uid: "e".into(),
            kind: "character".into(),
            name: "Lin".into(),
            names: BTreeMap::new(),
            aliases: vec![],
            blocked: vec![],
            summaries: summaries
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            rank: None,
            meta: WikiMeta::default(),
            first_chapter: None,
            first_chapter_shown: None,
            source: "ai".into(),
            updated_at: 0,
        }
    }

    #[test]
    fn short_id_is_the_start_of_the_uid() {
        let mut e = entry(&[]);
        assert_eq!(e.short_id(), "e");
        e.uid = "0123456789abcdef".into();
        assert_eq!(e.short_id(), "01234567");
    }

    #[test]
    fn shown_prefers_the_vietnamese_name() {
        let mut e = entry(&[]);
        assert_eq!(e.shown(), "Lin");
        e.names.insert("vi".into(), " Lâm ".into());
        assert_eq!(e.shown(), "Lâm");
    }

    #[test]
    fn summary_in_falls_back_to_raw_then_any() {
        let e = entry(&[("raw", "R"), ("vi", "V")]);
        assert_eq!(e.summary_in("vi"), "V");
        assert_eq!(e.summary_in("en"), "R");
        assert_eq!(entry(&[("de", "D")]).summary_in("en"), "D");
        assert_eq!(entry(&[]).summary_in("en"), "");
    }
}
