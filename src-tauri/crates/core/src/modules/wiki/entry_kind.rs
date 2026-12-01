/// Kinds of wiki entries.
pub const KINDS: &[&str] = &[
    "character",
    "place",
    "faction",
    "item",
    "level",
    "skill",
    "term",
    "other",
];

/// A known kind, else "other".
pub fn kind_of(kind: &str) -> &'static str {
    let k = kind.trim().to_ascii_lowercase();
    KINDS.iter().find(|x| **x == k).copied().unwrap_or("other")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_kind_is_other() {
        assert_eq!(kind_of(" Place "), "place");
        assert_eq!(kind_of("spell"), "other");
    }
}
