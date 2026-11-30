use crate::modules::wiki::{WikiEntry, WIKI_LANG};

/// An AI-made entry of `kind`, named `raw` in the book and `vi` in the wiki.
pub fn wiki_entry(uid: &str, kind: &str, raw: &str, vi: &str) -> WikiEntry {
    let mut e = WikiEntry {
        uid: uid.into(),
        kind: kind.into(),
        name: raw.into(),
        source: "ai".into(),
        ..Default::default()
    };
    e.names.insert(WIKI_LANG.into(), vi.into());
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_vietnamese_name() {
        assert_eq!(
            wiki_entry("a", "place", "Hua", "Hoa Sơn").shown(),
            "Hoa Sơn"
        );
    }
}
