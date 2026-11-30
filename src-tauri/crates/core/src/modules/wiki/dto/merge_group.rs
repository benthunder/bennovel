use super::WikiEntry;
use crate::modules::replace_rules::Rule;
use crate::modules::wiki::skip_key;
use serde::Serialize;

/// A group the AI found: `members` go into `into`, which takes `name`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MergeGroup {
    pub members: Vec<WikiEntry>,
    pub into: WikiEntry,
    pub name: String,
    /// The right original name for the kept entry, when its own is wrong; else empty.
    pub raw: String,
    /// The names applying it writes over in the translations (find → `name`).
    pub rules: Vec<Rule>,
    pub note: String,
}

impl MergeGroup {
    /// The entries it holds, as `skip_key` names them.
    pub fn key(&self) -> String {
        skip_key(
            std::iter::once(self.into.uid.as_str())
                .chain(self.members.iter().map(|m| m.uid.as_str())),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(uid: &str) -> WikiEntry {
        WikiEntry {
            uid: uid.into(),
            ..Default::default()
        }
    }

    #[test]
    fn key_does_not_depend_on_which_entry_is_kept() {
        let g = |into: &str, member: &str| MergeGroup {
            members: vec![entry(member)],
            into: entry(into),
            name: "x".into(),
            raw: String::new(),
            rules: vec![],
            note: String::new(),
        };
        assert_eq!(g("a", "b").key(), g("b", "a").key());
    }
}
