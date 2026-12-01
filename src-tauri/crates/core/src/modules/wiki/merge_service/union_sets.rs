use std::collections::{BTreeMap, HashMap};

/// Entries linked many to one (union-find): each set is kept as one entry.
#[derive(Default)]
pub(super) struct UnionSets {
    parent: HashMap<String, String>,
}

impl UnionSets {
    pub(super) fn root(&mut self, u: &str) -> String {
        let mut r = u.to_string();
        while let Some(n) = self.parent.get(&r).filter(|n| **n != r) {
            r = n.clone();
        }
        self.parent.insert(u.to_string(), r.clone());
        r
    }

    pub(super) fn link(&mut self, a: &str, b: &str) {
        let (ra, rb) = (self.root(a), self.root(b));
        if ra != rb {
            let (hi, lo) = if ra > rb { (ra, rb) } else { (rb, ra) };
            self.parent.insert(hi, lo);
        }
    }

    /// The linked sets, each by its root.
    pub(super) fn all(mut self) -> Vec<Vec<String>> {
        let mut sets: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let uids: Vec<String> = self.parent.keys().cloned().collect();
        for u in uids {
            let r = self.root(&u);
            sets.entry(r).or_default().push(u);
        }
        sets.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_entries_make_one_set() {
        let mut sets = UnionSets::default();
        sets.link("b", "a");
        sets.link("c", "b");
        sets.link("x", "y");
        let mut all: Vec<Vec<String>> = sets
            .all()
            .into_iter()
            .map(|mut s| {
                s.sort();
                s
            })
            .collect();
        all.sort();
        assert_eq!(all, vec![vec!["a", "b", "c"], vec!["x", "y"]]);
    }
}
