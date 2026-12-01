//! The entries smart merge offers to remove: titles and common nouns, and entries no
//! translated chapter wrote. The user's own entries are never offered.

use super::merge_records::MergeRecords;
use super::noun_rules::common_noun;
use super::{JunkEntry, JunkReason};

pub fn junk_entries(rec: &MergeRecords) -> Vec<JunkEntry> {
    let told = rec.any_found();
    rec.all
        .iter()
        .filter(|e| e.source != "user")
        .filter_map(|e| {
            let reason = if common_noun(&e.name) || common_noun(e.shown()) {
                JunkReason::CommonNoun
            } else if told && !rec.mentioned(e) {
                JunkReason::Unmentioned
            } else {
                return None;
            };
            Some(JunkEntry {
                entry: e.clone(),
                reason,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wiki_entry;

    fn found(rows: &[(&str, &str)]) -> Vec<(String, String, i64)> {
        rows.iter()
            .map(|(r, t)| (r.to_string(), t.to_string(), 1))
            .collect()
    }

    #[test]
    fn titles_and_unmentioned_entries_are_offered_but_not_the_users() {
        let mut mine = wiki_entry("mine", "character", "Ghost", "Bóng Ma");
        mine.source = "user".into();
        let all = vec![
            wiki_entry("saint", "character", "Saint", "thánh nhân"),
            wiki_entry("lin", "character", "Lin Dong", "Lâm Động"),
            wiki_entry("yan", "place", "Yan City", "Viêm Thành"),
            mine,
        ];
        let rec = MergeRecords::new(all, &found(&[("Lin Dong", "Lâm Động")]), &[], "zh");
        let got: Vec<(String, JunkReason)> = junk_entries(&rec)
            .into_iter()
            .map(|j| (j.entry.uid, j.reason))
            .collect();
        assert_eq!(
            got,
            vec![
                ("saint".to_string(), JunkReason::CommonNoun),
                ("yan".to_string(), JunkReason::Unmentioned)
            ]
        );
    }

    #[test]
    fn nothing_is_unmentioned_when_no_chapter_wrote_names() {
        let all = vec![wiki_entry("yan", "place", "Yan City", "Viêm Thành")];
        let rec = MergeRecords::new(all, &[], &[], "zh");
        assert!(junk_entries(&rec).is_empty());
    }
}
