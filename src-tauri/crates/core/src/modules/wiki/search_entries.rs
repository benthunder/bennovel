use super::WikiEntry;

/// Entries matching `query` in a name, alias, translation or description: the exact
/// name first, then names holding it; `limit` at most. An empty query is the first ones.
pub(crate) fn search_entries(all: Vec<WikiEntry>, query: &str, limit: usize) -> Vec<WikiEntry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return all.into_iter().take(limit).collect();
    }
    let mut found: Vec<WikiEntry> = all.into_iter().filter(|e| mentions(e, &q)).collect();
    found.sort_by_key(|e| {
        let name = e.name.to_lowercase();
        (name != q, !name.contains(&q), e.name.clone())
    });
    found.truncate(limit);
    found
}

fn mentions(e: &WikiEntry, q: &str) -> bool {
    let has = |s: &str| s.to_lowercase().contains(q);
    has(&e.name)
        || e.aliases.iter().any(|a| has(a))
        || e.names.values().any(|n| has(n))
        || e.summaries.values().any(|s| has(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wiki_entry;

    #[test]
    fn the_exact_name_comes_first_then_names_holding_it() {
        let all = vec![
            wiki_entry("a", "character", "Lin Dong Er", "x"),
            wiki_entry("b", "character", "Mo", "Lin"),
            wiki_entry("c", "character", "Lin", "Lâm"),
        ];
        let uids: Vec<String> = search_entries(all.clone(), " lin ", 8)
            .into_iter()
            .map(|e| e.uid)
            .collect();
        assert_eq!(uids, vec!["c", "a", "b"]);
        assert_eq!(search_entries(all.clone(), "lin", 1).len(), 1);
        assert_eq!(search_entries(all, "", 2).len(), 2);
    }
}
