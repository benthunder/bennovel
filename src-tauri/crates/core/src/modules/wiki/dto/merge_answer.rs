use serde::{Deserialize, Serialize};

/// One group as the AI answered it, by entry uid: stored as it came (the merge queue)
/// and turned into a `MergeGroup` against the wiki as it is when read.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MergeAnswer {
    pub uids: Vec<String>,
    #[serde(default)]
    pub keep: Option<String>,
    pub name: String,
    #[serde(default)]
    pub raw: String,
    #[serde(default)]
    pub why: String,
}

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    groups: Vec<ReplyGroup>,
}

#[derive(Deserialize)]
struct ReplyGroup {
    #[serde(default)]
    ids: Vec<usize>,
    #[serde(default)]
    keep: Option<usize>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    raw: String,
    #[serde(default)]
    why: String,
}

impl MergeAnswer {
    /// Reads the AI's reply about `block` (numbered from 1 in order) back by uid.
    /// With `one`, only the group holding entry [1].
    pub fn read(reply: &str, block: &[&str], one: bool) -> Vec<Self> {
        let groups = reply
            .find('{')
            .zip(reply.rfind('}'))
            .and_then(|(a, b)| reply.get(a..=b))
            .and_then(|json| serde_json::from_str::<Reply>(json).ok())
            .map(|r| r.groups)
            .unwrap_or_default();
        let mut out = Vec::new();
        for g in groups {
            let mut ids: Vec<usize> = g
                .ids
                .into_iter()
                .filter(|i| *i >= 1 && *i <= block.len())
                .collect();
            ids.sort();
            ids.dedup();
            if g.name.trim().is_empty() || ids.is_empty() || (one && !ids.contains(&1)) {
                continue;
            }
            out.push(Self {
                keep: g
                    .keep
                    .filter(|k| ids.contains(k))
                    .map(|k| block[k - 1].to_string()),
                uids: ids.iter().map(|i| block[i - 1].to_string()).collect(),
                name: g.name.trim().to_string(),
                raw: g.raw.trim().to_string(),
                why: g.why.trim().to_string(),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_groups_by_uid_and_drops_bad_ones() {
        let reply = r#"ok {"groups":[
            {"ids":[2,1,9],"keep":2,"name":" Tuyết Huy ","why":"same"},
            {"ids":[3],"name":""},
            {"ids":[9],"name":"x"}]}"#;
        let got = MergeAnswer::read(reply, &["a", "b", "c"], false);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].uids, vec!["a", "b"]);
        assert_eq!(got[0].keep.as_deref(), Some("b"));
        assert_eq!(got[0].name, "Tuyết Huy");
    }

    #[test]
    fn with_one_keeps_only_the_group_of_the_first_entry() {
        let reply = r#"{"groups":[{"ids":[2,3],"name":"x"},{"ids":[1],"keep":5,"name":"y"}]}"#;
        let got = MergeAnswer::read(reply, &["a", "b", "c"], true);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].uids, vec!["a"]);
        assert_eq!(got[0].keep, None);
    }

    #[test]
    fn a_reply_without_json_reads_as_nothing() {
        assert!(MergeAnswer::read("không có", &["a"], false).is_empty());
    }
}
