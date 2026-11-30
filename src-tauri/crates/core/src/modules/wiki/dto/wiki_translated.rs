use super::{TranslatedEntry, TranslatedRelation};
use serde::Deserialize;

/// The AI's reply to a request of `WikiTranslateService::translate`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct WikiTranslated {
    #[serde(default)]
    pub entries: Vec<TranslatedEntry>,
    #[serde(default)]
    pub relations: Vec<TranslatedRelation>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_list_may_be_missing() {
        let t: WikiTranslated = serde_json::from_str(r#"{"relations":[{"id":0}]}"#).unwrap();
        assert!(t.entries.is_empty());
        assert_eq!(t.relations.len(), 1);
    }
}
