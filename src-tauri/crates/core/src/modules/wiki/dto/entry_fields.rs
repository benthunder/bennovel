use super::{WikiEntryInput, WikiMeta};
use crate::modules::wiki::entry_kind::kind_of;
use crate::modules::wiki::name_rules::{clean_list, clean_names};
use crate::shared::AppError;
use std::collections::BTreeMap;

/// An entry's values as stored: trimmed, a known kind, meta and rank only where they fit.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryFields {
    pub kind: String,
    pub name: String,
    pub names: BTreeMap<String, String>,
    pub aliases: Vec<String>,
    pub summaries: BTreeMap<String, String>,
    pub rank: Option<i64>,
    pub meta: WikiMeta,
    /// "ai" or "user".
    pub source: String,
}

impl EntryFields {
    /// What the user wrote; it is theirs from now on.
    pub fn from_user(input: WikiEntryInput) -> Result<Self, AppError> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::Invalid("wiki-name-empty".into()));
        }
        let kind = kind_of(&input.kind);
        Ok(Self {
            kind: kind.into(),
            names: clean_names(input.names),
            aliases: clean_list(input.aliases, &name),
            summaries: clean_names(input.summaries),
            rank: input.rank.filter(|_| kind == "level"),
            meta: input.meta.for_kind(kind),
            source: "user".into(),
            name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(kind: &str, name: &str) -> WikiEntryInput {
        serde_json::from_value(serde_json::json!({
            "kind": kind,
            "name": name,
            "names": {" vi ": " Lâm ", "en": " "},
            "aliases": [" Lin Er ", "Lin", "Lin Er"],
            "rank": 3,
            "meta": {"system": "Tu tiên", "level": "Kim Đan"}
        }))
        .unwrap()
    }

    #[test]
    fn cleans_what_the_user_wrote() {
        let f = EntryFields::from_user(input("Character", " Lin ")).unwrap();
        assert_eq!((f.kind.as_str(), f.name.as_str()), ("character", "Lin"));
        assert_eq!(f.names.get("vi").map(String::as_str), Some("Lâm"));
        assert_eq!(f.aliases, vec!["Lin Er"]);
        assert_eq!((f.rank, f.meta.level.as_str()), (None, "Kim Đan"));
        assert_eq!(f.source, "user");
    }

    #[test]
    fn only_a_level_keeps_its_rank() {
        let f = EntryFields::from_user(input("level", "Kim Đan")).unwrap();
        assert_eq!((f.rank, f.meta.system.as_str()), (Some(3), "Tu tiên"));
    }

    #[test]
    fn a_blank_name_is_refused() {
        let e = EntryFields::from_user(input("place", " ")).unwrap_err();
        assert_eq!(e.to_string(), "wiki-name-empty");
    }
}
