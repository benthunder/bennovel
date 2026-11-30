//! Smart merge without AI: which of a book's entries look like one entity written two
//! ways ("Seol-Hwi" and "Seol Hwi", "Tuyết Hui" and "Tuyết Huy"), many into one.

use super::merge_rules::{
    keep_first, key, latin_pair, near, raw_close, raws_close, raws_of, rules_for, NEAR,
};
use super::{skip_key, EntryMerge, MergeReason, MergeSuggestion, RawName, WikiEntry};
use crate::shared::{cosine_distance, embed, fold};
use std::collections::{BTreeMap, HashMap, HashSet};

/// MergeSuggestions listed at most.
const MAX: usize = 300;

/// Chapters listed per original name at most.
const CHAPTERS_SHOWN: usize = 5;

/// Two entries (by their place in the list) that look like one, and why.
type Edge = (usize, usize, MergeReason);

/// The pairs of the book's live entries that look like one, before they are put
/// together (`to_one`). Pairs set aside (`skip`) are left out.
pub fn edges(all: &[WikiEntry], skips: &HashSet<String>) -> Vec<Edge> {
    struct Seen {
        name: String,
        raw: String,
        words: Vec<String>,
        vec: Vec<f32>,
    }
    let seen: Vec<Seen> = all
        .iter()
        .map(|e| {
            let n = e.shown();
            Seen {
                name: key(n),
                raw: key(&e.name),
                words: fold(&key(n)).split_whitespace().map(String::from).collect(),
                vec: embed(n),
            }
        })
        .collect();
    let mut out: Vec<Edge> = Vec::new();
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            let (a, b) = (&all[i], &all[j]);
            if a.kind != b.kind {
                continue;
            }
            // Two of the user's own entries are offered together only when they are
            // written the same (the user named both "Lâm Động": one entry, many originals).
            let both_user = a.source == "user" && b.source == "user";
            if a.kind == "level"
                && !a.meta.system.is_empty()
                && !b.meta.system.is_empty()
                && a.meta.system != b.meta.system
            {
                continue;
            }
            let (sa, sb) = (&seen[i], &seen[j]);
            let reason = if !sa.name.is_empty() && sa.name == sb.name {
                MergeReason::SameName
            } else if !sa.raw.is_empty()
                && (sa.raw == sb.raw || sa.raw == sb.name || sa.name == sb.raw)
            {
                MergeReason::SameRaw
            } else if sa.words.len() >= 2
                && sa.words.len() == sb.words.len()
                && sa.words.iter().any(|w| sb.words.contains(w))
                && cosine_distance(&sa.vec, &sb.vec) < NEAR
                && raws_close(a, b)
            {
                MergeReason::NearName
            } else {
                continue;
            };
            if both_user && reason == MergeReason::NearName {
                continue;
            }
            if skips.contains(&skip_key([a.uid.as_str(), b.uid.as_str()])) {
                continue;
            }
            out.push((i, j, reason));
        }
    }
    out
}

/// Puts linked entries together, many to one: each set of entries that look like one
/// (through any of `edges`) gets one entry to keep (`keep_first` over them all), and every
/// other entry of the set goes into it. An entry never goes into two entries, and a
/// chain ("Seol Hwi" ~ "Seol-Hwi" ~ "Tuyết Huy") ends in one kept entry instead of
/// pairs pointing at each other. The reason of a member is that of its own link to the
/// kept entry, else the weakest link it has (a near name is not ticked until the user
/// allows it). Two of the user's entries are never merged, so a set holding several
/// keeps the first and leaves the others out; a pair set aside is left out too.
pub fn to_one(all: &[WikiEntry], edges: &[Edge], skips: &HashSet<String>) -> Vec<MergeSuggestion> {
    let mut parent: Vec<usize> = (0..all.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for &(a, b, _) in edges {
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        if ra != rb {
            parent[ra.max(rb)] = ra.min(rb);
        }
    }
    let mut sets: BTreeMap<usize, Vec<usize>> = Default::default();
    for &(a, b, _) in edges {
        for i in [a, b] {
            let r = root(&mut parent, i);
            let set = sets.entry(r).or_default();
            if !set.contains(&i) {
                set.push(i);
            }
        }
    }
    let mut out = Vec::new();
    for set in sets.values() {
        let keep = set
            .iter()
            .copied()
            .reduce(|k, i| if keep_first(&all[k], &all[i]) { k } else { i })
            .expect("a set has entries");
        let into = &all[keep];
        let mut members: Vec<usize> = set.iter().copied().filter(|&i| i != keep).collect();
        members.sort_by_key(|&i| (all[i].first_chapter.unwrap_or(i64::MAX), i));
        for m in members {
            let from = &all[m];
            if skips.contains(&skip_key([from.uid.as_str(), into.uid.as_str()])) {
                continue;
            }
            let link = |x: usize, y: usize| {
                edges
                    .iter()
                    .find(|(a, b, _)| (*a == x && *b == y) || (*a == y && *b == x))
                    .map(|e| e.2)
            };
            let reason = link(m, keep).unwrap_or_else(|| {
                edges
                    .iter()
                    .filter(|(a, b, _)| *a == m || *b == m)
                    .map(|e| e.2)
                    .max()
                    .unwrap_or(MergeReason::NearName)
                    .max(MergeReason::SameRaw)
            });
            // Two of the user's own entries only when written the same.
            if from.source == "user" && into.source == "user" && reason == MergeReason::NearName {
                continue;
            }
            out.push(MergeSuggestion {
                rules: rules_for(from, into, all),
                from: from.clone(),
                into: into.clone(),
                reason,
                note: String::new(),
            });
        }
    }
    out
}

/// The book's live entries that look like one, for the user to review: many entries
/// into one kept entry each (`to_one`), the surest first.
pub fn suggest(all: &[WikiEntry], skips: &HashSet<String>) -> Vec<MergeSuggestion> {
    let mut out = to_one(all, &edges(all, skips), skips);
    // The kept entry's members stay together, the surest sets first.
    let best: HashMap<String, MergeReason> = out.iter().fold(HashMap::new(), |mut m, s| {
        let r = m.entry(s.into.uid.clone()).or_insert(s.reason);
        *r = (*r).min(s.reason);
        m
    });
    out.sort_by(|x, y| {
        (best[&x.into.uid], &x.into.uid, x.reason).cmp(&(best[&y.into.uid], &y.into.uid, y.reason))
    });
    out.truncate(MAX);
    out
}

/// What smart merge finds for entry `uid`: the original names the translations (and
/// the wiki) wrote as its name or close to it, and the pairs with this entry, from
/// `suggest` and from those names when another entry of the same kind has them.
pub fn for_entry(
    all: &[WikiEntry],
    skips: &HashSet<String>,
    found: &[(String, String, i64)],
    uid: &str,
) -> EntryMerge {
    let Some(me) = all.iter().find(|e| e.uid == uid) else {
        return EntryMerge::default();
    };
    let name = me.shown().to_string();
    let owner = |raw: &str| {
        all.iter()
            .find(|e| e.name.trim() == raw || e.aliases.iter().any(|a| a.trim() == raw))
            .map(|e| e.uid.clone())
    };
    let mut raws: Vec<RawName> = Vec::new();
    let mut add = |raw: &str, tr: &str, chapter: Option<i64>| {
        if !near(&name, tr) {
            return;
        }
        let exact = key(&name) == key(tr);
        // Only near in the translation: the original must be near one of this entry's too.
        if !exact && !raws_of(me).any(|r| raw_close(r, raw) || !latin_pair(r, raw)) {
            return;
        }
        match raws.iter_mut().find(|r| r.raw == raw && r.translated == tr) {
            Some(r) => {
                if let Some(c) = chapter {
                    if !r.chapters.contains(&c) && r.chapters.len() < CHAPTERS_SHOWN {
                        r.chapters.push(c);
                    }
                }
            }
            None => raws.push(RawName {
                raw: raw.to_string(),
                translated: tr.to_string(),
                chapters: chapter.into_iter().collect(),
                entry_uid: owner(raw),
                exact,
            }),
        }
    };
    for (raw, tr, chapter) in found {
        add(raw, tr, Some(*chapter));
    }
    for e in all {
        let tr = e.shown().to_string();
        for raw in std::iter::once(&e.name).chain(e.aliases.iter()) {
            add(raw.trim(), &tr, None);
        }
    }
    raws.sort_by_key(|r| (!r.exact, r.entry_uid.as_deref() != Some(uid)));
    let mut links = edges(all, skips);
    let at = |u: &str| all.iter().position(|e| e.uid == u);
    let mine = at(uid).expect("the entry is in the list");
    // The entries that own an original name translated as this one's name look like it too.
    for r in &raws {
        let Some(o) = r.entry_uid.as_deref().and_then(at) else {
            continue;
        };
        let other = &all[o];
        if o == mine
            || other.kind != me.kind
            || (other.source == "user" && me.source == "user" && !r.exact)
            || skips.contains(&skip_key([uid, other.uid.as_str()]))
            || links
                .iter()
                .any(|(a, b, _)| (*a == mine && *b == o) || (*a == o && *b == mine))
        {
            continue;
        }
        let reason = if r.exact {
            MergeReason::SameName
        } else {
            MergeReason::NearName
        };
        links.push((mine.min(o), mine.max(o), reason));
    }
    // The set this entry is in, many into one: it may go into another entry with the rest.
    let pairs: Vec<MergeSuggestion> = to_one(all, &links, skips);
    let kept = pairs
        .iter()
        .find(|s| s.from.uid == uid || s.into.uid == uid)
        .map(|s| s.into.uid.clone());
    let pairs = pairs
        .into_iter()
        .filter(|s| Some(&s.into.uid) == kept.as_ref())
        .collect();
    EntryMerge { raws, pairs }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(uid: &str, kind: &str, raw: &str, vi: &str) -> WikiEntry {
        WikiEntry {
            uid: uid.into(),
            kind: kind.into(),
            name: raw.into(),
            names: BTreeMap::from([("vi".to_string(), vi.to_string())]),
            source: "ai".into(),
            ..Default::default()
        }
    }

    fn pairs(s: &[MergeSuggestion]) -> Vec<(&str, &str, MergeReason)> {
        s.iter()
            .map(|x| (x.from.uid.as_str(), x.into.uid.as_str(), x.reason))
            .collect()
    }

    #[test]
    fn finds_names_written_two_ways_and_keeps_the_translated_one() {
        let all = [
            entry("a", "character", "Seol-Hwi", "Tuyết Huy"),
            entry("b", "character", "Seol Hwi", "Seol-Hwi"),
            entry("c", "character", "Seolhwi", "Tuyết Hui"),
            entry("d", "character", "Gu Dae-yeom", "Cừu Đại Diễm"),
            entry("e", "place", "Seolhwi Peak", "Tuyết Huy"),
        ];
        let s = suggest(&all, &HashSet::new());
        let p = pairs(&s);
        assert!(p.contains(&("b", "a", MergeReason::SameRaw)), "{p:?}");
        assert!(p.contains(&("c", "a", MergeReason::NearName)), "{p:?}");
        assert_eq!(p.len(), 2, "{p:?}");
        let rules = &s.iter().find(|x| x.from.uid == "b").unwrap().rules;
        let finds: Vec<_> = rules.iter().map(|r| r.find.as_str()).collect();
        assert_eq!(finds, vec!["Seol-Hwi", "Seol Hwi"]);
    }

    #[test]
    fn a_chain_of_names_goes_into_one_kept_entry() {
        let all = [
            entry("a", "character", "X1", "Tuyết Huy"),
            entry("b", "character", "Seol Hwi", "Tuyết Huy"),
            entry("c", "character", "Seol-Hwi", "Seol Hwi"),
        ];
        let s = suggest(&all, &HashSet::new());
        assert_eq!(s.len(), 2, "{s:?}");
        let kept = s[0].into.uid.clone();
        assert!(s.iter().all(|x| x.into.uid == kept));
        assert!(kept == "a" || kept == "b");
        let m = for_entry(&all, &HashSet::new(), &[], "c");
        assert_eq!(m.pairs.len(), 2);
        assert!(m.pairs.iter().all(|p| p.into.uid == kept));
    }

    #[test]
    fn two_of_the_users_entries_only_when_written_the_same() {
        let mut a = entry("a", "character", "a-a", "Lâm Động");
        a.source = "user".into();
        let mut b = entry("b", "character", "b-b", "Lâm Động");
        b.source = "user".into();
        let mut c = entry("c", "character", "c-c", "Lâm Đông");
        c.source = "user".into();
        let all = [a, b, c];
        let m = for_entry(&all, &HashSet::new(), &[], "b");
        assert_eq!(pairs(&m.pairs).len(), 1, "{:?}", m.pairs);
        assert!(for_entry(&all, &HashSet::new(), &[], "c").pairs.is_empty());
    }

    #[test]
    fn an_entry_lists_the_original_names_translated_as_its_name() {
        let all = [
            entry("a", "character", "Seol-Hwi", "Tuyết Huy"),
            entry("b", "character", "雪辉", "Tuyết Hui"),
            entry("d", "character", "Gu Dae-yeom", "Cừu Đại Diễm"),
        ];
        let found = [
            ("Seol Hwi".to_string(), "Tuyết Huy".to_string(), 2),
            ("Gu Dae-yeom".to_string(), "Cừu Đại Diễm".to_string(), 2),
        ];
        let m = for_entry(&all, &HashSet::new(), &found, "a");
        let raws: Vec<_> = m
            .raws
            .iter()
            .map(|r| (r.raw.as_str(), r.translated.as_str(), r.exact))
            .collect();
        assert_eq!(
            raws,
            vec![
                ("Seol-Hwi", "Tuyết Huy", true),
                ("Seol Hwi", "Tuyết Huy", true),
                ("雪辉", "Tuyết Hui", false)
            ]
        );
        assert_eq!(
            (m.raws[1].chapters.clone(), m.raws[1].entry_uid.clone()),
            (vec![2], None)
        );
        assert_eq!(m.raws[2].entry_uid.as_deref(), Some("b"));
        assert_eq!(pairs(&m.pairs), vec![("b", "a", MergeReason::NearName)]);
    }

    #[test]
    fn a_pair_set_aside_is_left_out() {
        let all = [
            entry("a", "character", "Seol-Hwi", "Tuyết Huy"),
            entry("b", "character", "Seol Hwi", "Tuyết Huy"),
        ];
        assert_eq!(suggest(&all, &HashSet::new()).len(), 1);
        let skips = HashSet::from([skip_key(["b", "a"])]);
        assert!(suggest(&all, &skips).is_empty());
        assert!(for_entry(&all, &skips, &[], "a").pairs.is_empty());
    }

    #[test]
    fn near_translations_of_two_different_originals_are_not_a_pair() {
        let all = [
            entry("a", "character", "Ack Bi", "Ác Bi"),
            entry("b", "character", "Heuk Bi", "Hắc Bỉ"),
        ];
        assert!(suggest(&all, &HashSet::new()).is_empty());
        let m = for_entry(&all, &HashSet::new(), &[], "a");
        assert!(m.pairs.is_empty());
        assert!(m.raws.iter().all(|r| r.raw != "Heuk Bi"));
    }
}
