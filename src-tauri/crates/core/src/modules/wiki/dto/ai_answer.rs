use super::{AiEntry, AiRelation};
use crate::shared::parse_object;
use serde::Deserialize;

/// What the AI found in a text, as one JSON object.
#[derive(Debug, Default, Deserialize)]
pub struct AiAnswer {
    #[serde(default)]
    pub entries: Vec<AiEntry>,
    #[serde(default)]
    pub relations: Vec<AiRelation>,
}

impl AiAnswer {
    /// The answer anywhere in a reply; None when it holds no such object.
    pub fn parse(reply: &str) -> Option<Self> {
        parse_object(reply)
    }

    /// Whether any of `found` reads as an answer.
    pub fn any_in(found: &[String]) -> bool {
        found.iter().any(|f| Self::parse(f).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_object_inside_a_reply() {
        let a = AiAnswer::parse(r#"ok {"entries": [{"name": "Lin"}]} bye"#).unwrap();
        assert_eq!((a.entries.len(), a.relations.len()), (1, 0));
        assert!(AiAnswer::parse("nothing").is_none());
        assert!(AiAnswer::any_in(&["x".into(), r#"{"entries": []}"#.into()]));
        assert!(!AiAnswer::any_in(&["x".into()]));
    }
}
