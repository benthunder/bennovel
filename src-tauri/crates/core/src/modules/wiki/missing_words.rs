use super::relation_kind::rel_type;
use super::{WikiEntry, WikiRelation};

/// What `lang` is still missing: entries without a name or description in it, and free
/// relations without words in it. `raw` (the book's own language) asks only for
/// descriptions.
pub(crate) fn missing_words(
    entries: Vec<WikiEntry>,
    relations: Vec<WikiRelation>,
    lang: &str,
    raw: bool,
) -> (Vec<WikiEntry>, Vec<WikiRelation>) {
    let entries = entries
        .into_iter()
        .filter(|e| {
            let no_name = !raw && !e.names.contains_key(lang);
            let no_summary = !e.summaries.is_empty() && !e.summaries.contains_key(lang);
            no_name || no_summary
        })
        .collect();
    let relations = match raw {
        true => Vec::new(),
        false => relations
            .into_iter()
            .filter(|r| rel_type(&r.kind).is_none() && !r.labels.contains_key(lang))
            .collect(),
    };
    (entries, relations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wiki_entry;
    use std::collections::BTreeMap;

    fn relation(kind: &str) -> WikiRelation {
        WikiRelation {
            uid: kind.into(),
            from_uid: "a".into(),
            to_uid: "b".into(),
            kind: kind.into(),
            labels: BTreeMap::new(),
            note: String::new(),
            first_chapter: None,
            first_chapter_shown: None,
        }
    }

    #[test]
    fn names_descriptions_and_free_relations_are_missing() {
        let mut lin = wiki_entry("a", "character", "林动", "Lâm Động");
        lin.summaries.insert("vi".into(), "Nhân vật chính.".into());
        let city = wiki_entry("b", "place", "炎城", "");
        let rels = vec![relation("nghĩa phụ"), relation("located_in")];
        let (e, r) = missing_words(vec![lin.clone(), city.clone()], rels.clone(), "en", false);
        assert_eq!((e.len(), r.len()), (2, 1));
        // In the book's language only descriptions are asked for.
        let (e, r) = missing_words(vec![lin, city], rels, "zh", true);
        assert_eq!((e.len(), r.len()), (1, 0));
    }
}
