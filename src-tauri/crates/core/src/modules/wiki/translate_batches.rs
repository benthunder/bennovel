//! Wiki translation requests: what each item asks for, and items cut into batches.

use super::{TranslateSection, WikiEntry, WikiRelation};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Text of the entries or relations put in one request, in characters (about 1,500
/// tokens): the reply is about as long, so both stay well inside any model's limits.
const BATCH_CHARS: usize = 5_000;
/// Entries or relations put in one request at most, however short.
const BATCH_ITEMS: usize = 25;

/// An item to translate: its place in what is missing, and what is sent for it.
pub(crate) type Item = (usize, Value);

/// The requests for what `lang` is missing: one section per kind of entry, then the
/// relations, each in batches. `raw` asks for descriptions only.
pub(crate) fn jobs(
    entries: &[WikiEntry],
    relations: &[WikiRelation],
    lang: &str,
    raw: bool,
) -> Vec<(TranslateSection, Vec<Item>)> {
    let mut kinds: BTreeMap<&str, Vec<Item>> = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        let mut v = json!({ "original_name": e.name, "kind": e.kind });
        if !raw && !e.names.contains_key(lang) {
            v["name"] = json!("?");
        }
        if !e.summaries.is_empty() && !e.summaries.contains_key(lang) {
            v["summary"] = json!("?");
            v["summary_now"] = json!(e.summary_in(lang));
        }
        if let Some(n) = e.names.values().next() {
            v["known_as"] = json!(n);
        }
        kinds.entry(e.kind.as_str()).or_default().push((i, v));
    }
    let rels: Vec<Item> = relations
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let now = r.labels.values().next().unwrap_or(&r.kind);
            (i, json!({ "label": "?", "words_now": now }))
        })
        .collect();
    let mut out: Vec<(TranslateSection, Vec<Item>)> = Vec::new();
    for items in kinds.into_values() {
        out.extend(
            batches(items)
                .into_iter()
                .map(|b| (TranslateSection::Entries, b)),
        );
    }
    out.extend(
        batches(rels)
            .into_iter()
            .map(|b| (TranslateSection::Relations, b)),
    );
    out
}

/// `items` in batches of about `BATCH_CHARS` and at most `BATCH_ITEMS`, in order; one
/// longer than that goes alone.
fn batches(items: Vec<Item>) -> Vec<Vec<Item>> {
    let mut out: Vec<Vec<Item>> = Vec::new();
    let mut size = 0;
    for item in items {
        let len = item.1.to_string().chars().count();
        match out.last_mut() {
            Some(b) if b.len() < BATCH_ITEMS && size + len <= BATCH_CHARS => {
                b.push(item);
                size += len;
            }
            _ => {
                out.push(vec![item]);
                size = len;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wiki_entry;

    #[test]
    fn asks_only_for_what_is_missing_one_section_per_kind() {
        let mut lin = wiki_entry("a", "character", "林动", "Lâm Động");
        lin.summaries.insert("vi".into(), "Nhân vật chính.".into());
        let mut city = wiki_entry("b", "place", "炎城", "");
        city.names.clear();
        let jobs = jobs(&[lin, city], &[], "en", false);
        assert_eq!(jobs.len(), 2);
        let (section, items) = &jobs[0];
        assert_eq!(*section, TranslateSection::Entries);
        assert_eq!(items[0].1["summary"], "?");
        assert_eq!(items[0].1["known_as"], "Lâm Động");
        // No description anywhere, so none is asked for.
        assert!(jobs[1].1[0].1.get("summary").is_none());
        assert_eq!(jobs[1].1[0].0, 1);
    }

    #[test]
    fn long_items_go_a_few_to_a_batch_short_ones_25() {
        let long: Vec<Item> = (0..12).map(|i| (i, json!("长".repeat(900)))).collect();
        assert!(batches(long).iter().all(|b| b.len() <= 6));
        let short: Vec<Item> = (0..30).map(|i| (i, json!(i))).collect();
        let sizes: Vec<usize> = batches(short).iter().map(Vec::len).collect();
        assert_eq!(sizes, vec![25, 5]);
    }
}
