use bennovel_core::modules::wiki::WikiRelation;
use sea_orm::FromQueryResult;

/// A `wiki_relations` row with its chapter's shown number; `labels` still as text.
#[derive(Debug, FromQueryResult)]
pub struct WikiRelationRow {
    pub uid: String,
    pub from_uid: String,
    pub to_uid: String,
    pub kind: String,
    pub note: String,
    pub first_chapter: Option<i64>,
    pub labels: String,
    pub first_chapter_shown: Option<f64>,
}

impl From<WikiRelationRow> for WikiRelation {
    fn from(r: WikiRelationRow) -> Self {
        WikiRelation {
            uid: r.uid,
            from_uid: r.from_uid,
            to_uid: r.to_uid,
            kind: r.kind,
            labels: serde_json::from_str(&r.labels).unwrap_or_default(),
            note: r.note,
            first_chapter: r.first_chapter,
            first_chapter_shown: r.first_chapter_shown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_labels() {
        let r = WikiRelation::from(WikiRelationRow {
            uid: "r".into(),
            from_uid: "a".into(),
            to_uid: "b".into(),
            kind: "x".into(),
            note: String::new(),
            first_chapter: None,
            labels: r#"{"vi":"bạn"}"#.into(),
            first_chapter_shown: None,
        });
        assert_eq!(r.labels.get("vi").map(String::as_str), Some("bạn"));
    }
}
