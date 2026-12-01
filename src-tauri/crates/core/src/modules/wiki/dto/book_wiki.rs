use super::{WikiEntry, WikiRelation};
use serde::Serialize;

/// A book's wiki as the app shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookWiki {
    pub entries: Vec<WikiEntry>,
    pub relations: Vec<WikiRelation>,
    /// Translating updates the wiki.
    pub auto: bool,
    pub last_error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let w = BookWiki {
            entries: vec![],
            relations: vec![],
            auto: true,
            last_error: Some("x".into()),
        };
        let v = serde_json::to_value(&w).unwrap();
        assert_eq!(v["lastError"], "x");
        assert_eq!(v["auto"], true);
    }
}
