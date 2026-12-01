use bennovel_core::modules::wiki::WikiEntry;
use sea_orm::FromQueryResult;

/// A `wiki_entries` row with its chapter's shown number; JSON columns still as text.
#[derive(Debug, FromQueryResult)]
pub struct WikiEntryRow {
    pub novel_id: i64,
    pub uid: String,
    pub kind: String,
    pub name: String,
    pub names: String,
    pub aliases: String,
    pub summaries: String,
    pub first_chapter: Option<i64>,
    pub source: String,
    pub updated_at: i64,
    pub rank: Option<i64>,
    pub first_chapter_shown: Option<f64>,
    pub meta: String,
    pub blocked: String,
}

impl From<WikiEntryRow> for WikiEntry {
    /// Broken JSON reads as empty, as the legacy reader did.
    fn from(r: WikiEntryRow) -> Self {
        WikiEntry {
            uid: r.uid,
            kind: r.kind,
            name: r.name,
            names: serde_json::from_str(&r.names).unwrap_or_default(),
            aliases: serde_json::from_str(&r.aliases).unwrap_or_default(),
            blocked: serde_json::from_str(&r.blocked).unwrap_or_default(),
            summaries: serde_json::from_str(&r.summaries).unwrap_or_default(),
            rank: r.rank,
            meta: serde_json::from_str(&r.meta).unwrap_or_default(),
            first_chapter: r.first_chapter,
            first_chapter_shown: r.first_chapter_shown,
            source: r.source,
            updated_at: r.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_columns_and_tolerates_broken_ones() {
        let row = WikiEntryRow {
            novel_id: 1,
            uid: "a".into(),
            kind: "character".into(),
            name: "Lin".into(),
            names: r#"{"vi":"Lâm"}"#.into(),
            aliases: "not json".into(),
            summaries: "{}".into(),
            first_chapter: Some(2),
            source: "ai".into(),
            updated_at: 1,
            rank: None,
            first_chapter_shown: Some(629.0),
            meta: r#"{"level":"Kim Đan"}"#.into(),
            blocked: "[]".into(),
        };
        let e = WikiEntry::from(row);
        assert_eq!(e.names.get("vi").map(String::as_str), Some("Lâm"));
        assert!(e.aliases.is_empty());
        assert_eq!(e.meta.level, "Kim Đan");
        assert_eq!(e.first_chapter_shown, Some(629.0));
    }
}
