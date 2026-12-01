//! Smart merge with AI, the pure part: which entries go in one request, and the AI's
//! answer read back as groups against the wiki as it is now.

use super::merge_records::MergeRecords;
use super::merge_rules::key;
use super::noun_rules::common_noun;
use super::{EntryMerge, MergeAnswer, MergeGroup, MergeReason, MergeSuggestion, WikiEntry};
use crate::shared::{cosine_distance, embed, fold};
use std::collections::{BTreeMap, HashMap};

/// Letters in one request's list, about: a unit is never cut, so one may go over.
pub const BLOCK: usize = 10_000;
/// Entries of its kind with the closest names sent with one entry at most.
const FOR_ENTRY: usize = 40;

/// A group the AI answered, against the wiki now: entries gone since (merged, removed)
/// are left out. The user's own entry is the one kept; two of the user's are never
/// merged; a group of one entry counts only when its name or original name changes.
pub fn build(rec: &MergeRecords, a: &MergeAnswer) -> Option<MergeGroup> {
    let name = a.name.trim().to_string();
    let entries: Vec<&WikiEntry> = a.uids.iter().filter_map(|u| rec.get(u)).collect();
    if name.is_empty() || entries.is_empty() {
        return None;
    }
    if entries.iter().any(|e| e.kind != entries[0].kind) {
        return None;
    }
    // A title ("thánh nhân", "hòa thượng") can stand for several people: never renamed
    // to one of them, nor merged into one.
    if common_noun(&name)
        || entries
            .iter()
            .any(|e| common_noun(e.shown()) || common_noun(&e.name))
    {
        return None;
    }
    let users: Vec<&&WikiEntry> = entries.iter().filter(|e| e.source == "user").collect();
    if users.len() > 1 {
        return None;
    }
    let into: &WikiEntry = match users.first() {
        Some(u) => u,
        None => a
            .keep
            .as_deref()
            .and_then(|k| entries.iter().find(|e| e.uid == k).copied())
            .unwrap_or(entries[0]),
    };
    let members: Vec<&WikiEntry> = entries
        .iter()
        .copied()
        .filter(|e| e.uid != into.uid)
        .collect();
    // A right original name is not the Vietnamese one (unless the book is Vietnamese),
    // nor the kept entry's own, nor one another entry outside the group goes by: it
    // could never be taken, and the group would come back after each merge.
    let raw = a.raw.trim();
    let raw = if raw.is_empty()
        || raw == into.name.trim()
        || (rec.book != "Vietnamese" && key(raw) == key(&name))
        || rec
            .all
            .iter()
            .any(|e| e.name.trim() == raw && !a.uids.contains(&e.uid))
    {
        String::new()
    } else {
        raw.to_string()
    };
    if members.is_empty() && name == into.shown() && raw.is_empty() {
        return None;
    }
    Some(MergeGroup {
        rules: rec.rules(&members, into, &name),
        members: members.into_iter().cloned().collect(),
        into: into.clone(),
        name,
        raw,
        note: a.why.trim().to_string(),
    })
}

/// The block asked about one entry: the entry first, then the candidates found on the
/// device (`local`), then the closest names of its kind, as many as fit one block.
pub fn entry_block<'a>(rec: &'a MergeRecords, uid: &str, local: &EntryMerge) -> Vec<&'a WikiEntry> {
    let Some(me) = rec.get(uid) else {
        return vec![];
    };
    let mut uids: Vec<&str> = vec![me.uid.as_str()];
    for p in &local.pairs {
        uids.push(&p.from.uid);
        uids.push(&p.into.uid);
    }
    for r in &local.raws {
        if let Some(e) = r.entry_uid.as_deref().and_then(|u| rec.get(u)) {
            if e.kind == me.kind {
                uids.push(&e.uid);
            }
        }
    }
    let v = embed(me.shown());
    let mut near: Vec<(&WikiEntry, f32)> = rec
        .all
        .iter()
        .filter(|e| e.kind == me.kind && e.uid != me.uid)
        .map(|e| (e, cosine_distance(&v, &embed(e.shown()))))
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    uids.extend(
        near.into_iter()
            .take(FOR_ENTRY)
            .map(|(e, _)| e.uid.as_str()),
    );
    let mut picked: Vec<&WikiEntry> = Vec::new();
    for u in uids {
        if let Some(e) = rec.get(u) {
            if !picked.iter().any(|p| p.uid == e.uid) {
                picked.push(e);
            }
        }
    }
    let mut used = 0;
    picked
        .into_iter()
        .enumerate()
        .take_while(|(i, e)| {
            used += rec.size(e);
            *i == 0 || used <= BLOCK
        })
        .map(|(_, e)| e)
        .collect()
}

/// The whole wiki cut in blocks, as entry uids: what the merge queue stores.
pub fn wiki_blocks(rec: &MergeRecords, pairs: &[MergeSuggestion]) -> Vec<Vec<String>> {
    uid_blocks(rec, &units(rec, pairs))
}

/// `units` packed in blocks (`blocks`), as entry uids.
pub fn uid_blocks(rec: &MergeRecords, units: &[Vec<usize>]) -> Vec<Vec<String>> {
    blocks(rec, units)
        .into_iter()
        .map(|b| b.into_iter().map(|i| rec.all[i].uid.clone()).collect())
        .collect()
}

fn root(p: &mut [usize], mut i: usize) -> usize {
    while p[i] != i {
        p[i] = p[p[i]];
        i = p[i];
    }
    i
}

fn join(p: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (root(p, a), root(p, b));
    p[ra] = rb;
}

/// The units of the whole wiki: each group the device found (entries joined by its
/// pairs, or by an original name a chapter translated as another entry's name) and each
/// other entry alone, by kind, then by name. A block holds many units.
pub fn units(rec: &MergeRecords, pairs: &[MergeSuggestion]) -> Vec<Vec<usize>> {
    let index: HashMap<&str, usize> = rec
        .all
        .iter()
        .enumerate()
        .map(|(i, e)| (e.uid.as_str(), i))
        .collect();
    let mut parent: Vec<usize> = (0..rec.all.len()).collect();
    // Near names are not joined: a chain of them ("Tên 1", "Tên 2"…) would make one unit
    // of a whole kind.
    for s in pairs.iter().filter(|s| s.reason != MergeReason::NearName) {
        if let (Some(&a), Some(&b)) = (
            index.get(s.from.uid.as_str()),
            index.get(s.into.uid.as_str()),
        ) {
            join(&mut parent, a, b);
        }
    }
    // An original name of B that a chapter translated as A's name joins A and B.
    let mut by_name: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, e) in rec.all.iter().enumerate() {
        by_name
            .entry((e.kind.clone(), key(e.shown())))
            .or_default()
            .push(i);
    }
    for (b, e) in rec.all.iter().enumerate() {
        for (tr, _) in rec.spellings(e) {
            for &a in by_name
                .get(&(e.kind.clone(), key(&tr)))
                .into_iter()
                .flatten()
            {
                if a != b {
                    join(&mut parent, a, b);
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..rec.all.len() {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> = groups.into_values().collect();
    out.sort_by_key(|u| {
        let e = &rec.all[u[0]];
        (e.kind.clone(), fold(e.shown()))
    });
    out
}

/// Packs units into blocks of about `BLOCK` letters, one kind per block, never cutting a
/// unit. A block of one entry alone is still sent: its name may be wrong.
pub fn blocks(rec: &MergeRecords, units: &[Vec<usize>]) -> Vec<Vec<usize>> {
    // A unit bigger than a block (rare: many entries written alike) is cut by name.
    let mut parts: Vec<Vec<usize>> = Vec::new();
    for u in units {
        let mut cur: Vec<usize> = Vec::new();
        let mut used = 0;
        for &i in u {
            let n = rec.size(&rec.all[i]);
            if !cur.is_empty() && used + n > BLOCK {
                parts.push(std::mem::take(&mut cur));
                used = 0;
            }
            cur.push(i);
            used += n;
        }
        parts.push(cur);
    }
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut used = 0;
    for u in &parts {
        let n: usize = u.iter().map(|&i| rec.size(&rec.all[i])).sum();
        let kind_changes = cur
            .first()
            .is_some_and(|&i| rec.all[i].kind != rec.all[u[0]].kind);
        if !cur.is_empty() && (kind_changes || used + n > BLOCK) {
            out.push(std::mem::take(&mut cur));
            used = 0;
        }
        cur.extend(u);
        used += n;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::{RawName, WIKI_LANG};
    use crate::testing::wiki_entry;

    fn answer(uids: &[&str], keep: Option<&str>, name: &str, raw: &str) -> MergeAnswer {
        MergeAnswer {
            uids: uids.iter().map(|u| u.to_string()).collect(),
            keep: keep.map(str::to_string),
            name: name.into(),
            raw: raw.into(),
            why: " cùng một người ".into(),
        }
    }

    fn records(all: Vec<WikiEntry>, found: &[(&str, &str, i64)], lang: &str) -> MergeRecords {
        let found: Vec<(String, String, i64)> = found
            .iter()
            .map(|(r, t, c)| (r.to_string(), t.to_string(), *c))
            .collect();
        MergeRecords::new(all, &found, &[], lang)
    }

    #[test]
    fn builds_a_group_into_the_kept_entry_with_its_rules() {
        let rec = records(
            vec![
                wiki_entry("a", "character", "Seol-Hwi", "Seol-Hwi"),
                wiki_entry("b", "character", "Seol Hwi", "Tuyết Hui"),
            ],
            &[],
            "ko",
        );
        let g = build(
            &rec,
            &answer(&["a", "b", "gone"], Some("a"), "Tuyết Huy", ""),
        )
        .unwrap();
        assert_eq!(g.into.uid, "a");
        assert_eq!(g.members.len(), 1);
        assert_eq!(g.note, "cùng một người");
        assert!(g.rules.iter().any(|r| r.find == "Tuyết Hui"));
    }

    #[test]
    fn the_users_entry_is_kept_and_two_of_theirs_never_merge() {
        let mut a = wiki_entry("a", "character", "Ahn", "An");
        let mut b = wiki_entry("b", "character", "Baek", "Bạch");
        b.source = "user".into();
        let rec = records(vec![a.clone(), b.clone()], &[], "ko");
        let g = build(&rec, &answer(&["a", "b"], Some("a"), "Chân", "")).unwrap();
        assert_eq!(g.into.uid, "b");
        a.source = "user".into();
        let rec = records(vec![a, b], &[], "ko");
        assert!(build(&rec, &answer(&["a", "b"], None, "Chân", "")).is_none());
    }

    #[test]
    fn entries_of_two_kinds_are_no_group() {
        let rec = records(
            vec![
                wiki_entry("a", "character", "Hua", "Hoa"),
                wiki_entry("b", "place", "Hua", "Hoa Sơn"),
            ],
            &[],
            "ko",
        );
        assert!(build(&rec, &answer(&["a", "b"], None, "Hoa Sơn", "")).is_none());
    }

    #[test]
    fn a_title_is_never_renamed_to_a_name_nor_merged() {
        let rec = records(
            vec![
                wiki_entry(
                    "saint",
                    "character",
                    "Tông sư Quan Hồ Thư Viện",
                    "thánh nhân",
                ),
                wiki_entry(
                    "monk",
                    "character",
                    "Vân Nê hòa thượng",
                    "Vân Nê hòa thượng",
                ),
                wiki_entry("van", "character", "Vân Nê", "Vân Nê"),
                wiki_entry("master", "character", "Shifu", "sư phụ"),
            ],
            &[],
            "zh",
        );
        // A title alone is not renamed to one person's name.
        assert!(build(&rec, &answer(&["saint"], None, "Đồng Thanh Thanh", "")).is_none());
        // Nor merged with a person.
        assert!(build(&rec, &answer(&["master", "van"], None, "Vân Nê", "")).is_none());
        // Nor is a person renamed to a title.
        assert!(build(&rec, &answer(&["van"], None, "hòa thượng", "")).is_none());
        // The same name with its title is still one person.
        let g = build(&rec, &answer(&["monk", "van"], None, "Vân Nê", "")).unwrap();
        assert_eq!(g.members.len(), 1);
    }

    #[test]
    fn one_entry_counts_only_when_its_name_or_original_changes() {
        let rec = records(
            vec![
                wiki_entry("c", "character", "Jin Ho", "Chân Hạo"),
                wiki_entry("d", "character", "Seol-Hwi", "Tiết Huy"),
            ],
            &[],
            "en",
        );
        assert!(build(&rec, &answer(&["c"], None, "Chân Hạo", "")).is_none());
        // A Vietnamese original is no fix in an English book.
        assert!(build(&rec, &answer(&["c"], None, "Chân Hạo", "Chân Hạo")).is_none());
        // Nor one another entry already has.
        assert!(build(&rec, &answer(&["c"], None, "Chân Hạo", "Seol-Hwi")).is_none());
        let g = build(&rec, &answer(&["c"], None, "Chân Hạo", "Jin-Ho")).unwrap();
        assert_eq!(g.raw, "Jin-Ho");
        assert!(build(&rec, &answer(&["c"], None, "Trần Hạo", "")).is_some());
    }

    #[test]
    fn a_vietnamese_book_keeps_a_vietnamese_original() {
        let rec = records(
            vec![wiki_entry("c", "character", "Chan Hao", "Chân Hạo")],
            &[],
            "vi",
        );
        let g = build(&rec, &answer(&["c"], None, "Chân Hạo", "Chân Hạo")).unwrap();
        assert_eq!(g.raw, "Chân Hạo");
    }

    #[test]
    fn units_join_sources_translated_as_one_target() {
        let rec = records(
            vec![
                wiki_entry("a", "character", "Seol-Hwi", "Tuyết Huy"),
                wiki_entry("b", "character", "薛辉", "Tiết Huy"),
                wiki_entry("c", "character", "Gu", "Cừu Đại Diễm"),
            ],
            &[("薛辉", "Tuyết Huy", 1)],
            "zh",
        );
        let u = units(&rec, &[]);
        let uid = |i: usize| rec.all[i].uid.as_str();
        let with_a = u.iter().find(|x| x.iter().any(|&i| uid(i) == "a")).unwrap();
        assert!(with_a.iter().any(|&i| uid(i) == "b"));
        assert!(!with_a.iter().any(|&i| uid(i) == "c"));
    }

    #[test]
    fn blocks_hold_one_kind_within_the_size_and_every_entry_once() {
        let long = "Một mô tả dài. ".repeat(20);
        let mut all: Vec<WikiEntry> = (0..80)
            .map(|i| {
                let mut e = wiki_entry(
                    &format!("e{i}"),
                    "character",
                    &format!("Raw {i:02}"),
                    &format!("Tên {i:02}"),
                );
                e.summaries.insert(WIKI_LANG.into(), long.clone());
                e
            })
            .collect();
        all.push(wiki_entry("p", "place", "Hua", "Hoa Sơn"));
        let rec = records(all, &[], "ko");
        let bl = blocks(&rec, &units(&rec, &[]));
        assert!(bl.len() >= 3, "{}", bl.len());
        for b in &bl {
            assert!(b.iter().all(|&i| rec.all[i].kind == rec.all[b[0]].kind));
            let n: usize = b.iter().map(|&i| rec.size(&rec.all[i])).sum();
            assert!(n <= BLOCK || b.len() == 1, "{n}");
        }
        assert_eq!(bl.iter().map(Vec::len).sum::<usize>(), 81);
        assert_eq!(wiki_blocks(&rec, &[]).concat().len(), 81);
    }

    #[test]
    fn an_entry_block_starts_with_the_entry_then_the_devices_candidates() {
        let rec = records(
            vec![
                wiki_entry("a", "character", "Seol-Hwi", "Seol-Hwi"),
                wiki_entry("b", "character", "Seol Hwi", "Tuyết Hui"),
                wiki_entry("c", "character", "Gu", "Cừu Đại Diễm"),
                wiki_entry("p", "place", "Hua", "Hoa Sơn"),
            ],
            &[],
            "ko",
        );
        let local = EntryMerge {
            raws: vec![RawName {
                raw: "Gu".into(),
                translated: "Seol-Hwi".into(),
                chapters: vec![],
                entry_uid: Some("c".into()),
                exact: true,
            }],
            pairs: vec![],
        };
        let uids: Vec<&str> = entry_block(&rec, "a", &local)
            .iter()
            .map(|e| e.uid.as_str())
            .collect();
        assert_eq!(&uids[..2], &["a", "c"]);
        assert!(uids.contains(&"b"));
        assert!(!uids.contains(&"p"));
        assert!(entry_block(&rec, "missing", &local).is_empty());
    }
}
