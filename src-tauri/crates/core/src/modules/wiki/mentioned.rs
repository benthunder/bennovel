use super::WikiEntry;
use crate::shared::Finder;

/// Entries named in `text` (by name or alias), the most mentioned first.
pub(crate) fn mentioned(all: Vec<WikiEntry>, text: &str) -> Vec<WikiEntry> {
    let names: Vec<Vec<&str>> = all
        .iter()
        .map(|e| {
            std::iter::once(e.name.as_str())
                .chain(e.aliases.iter().map(String::as_str))
                .collect()
        })
        .collect();
    let hits = Finder::new(&names).hits(text);
    let mut found: Vec<(usize, WikiEntry)> = hits
        .into_iter()
        .zip(all)
        .filter(|(hits, _)| *hits > 0)
        .collect();
    found.sort_by_key(|(hits, _)| std::cmp::Reverse(*hits));
    found.into_iter().map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wiki_entry;

    #[test]
    fn the_most_named_comes_first_aliases_count() {
        let mut mo = wiki_entry("mo", "character", "Mo Fan", "Mạc Phàm");
        mo.aliases = vec!["Fan".into()];
        let all = vec![
            wiki_entry("lin", "character", "Lin Dong", "Lâm Động"),
            mo,
            wiki_entry("x", "place", "Yan City", ""),
        ];
        let found = mentioned(all, "Lin Dong met Mo Fan. Fan smiled.");
        let uids: Vec<&str> = found.iter().map(|e| e.uid.as_str()).collect();
        assert_eq!(uids, vec!["mo", "lin"]);
    }
}
