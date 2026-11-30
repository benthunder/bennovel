use serde::Deserialize;

/// What to translate again: an entry, or words selected in a chapter.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RetranslateTarget {
    pub uid: Option<String>,
    /// The words selected (as the reader showed them: translated or raw).
    pub text: String,
    /// The chapter they were selected in (0-based reading order).
    pub chapter_index: Option<usize>,
    /// Names the AI gave before for it ("Ask again"): another one is wanted.
    pub avoid: Vec<String>,
    /// The paragraph the words were selected in, as the reader showed it: its passage
    /// goes first.
    pub passage: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ui_shape() {
        let t: RetranslateTarget =
            serde_json::from_str(r#"{"text":"Lâm","chapterIndex":0}"#).unwrap();
        assert_eq!((t.text.as_str(), t.chapter_index), ("Lâm", Some(0)));
        assert!(t.uid.is_none() && t.avoid.is_empty());
    }
}
