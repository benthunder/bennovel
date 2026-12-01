use serde::Serialize;

/// What merging picked pairs or groups did.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MergeApplied {
    pub merged: usize,
    /// Paragraphs the merged names were written over in.
    pub rules: usize,
    /// Entries that took the AI's final name.
    pub renamed: usize,
    /// Entries whose wrong original name was put right.
    pub fixed: usize,
}

impl MergeApplied {
    pub fn add(&mut self, other: &MergeApplied) {
        self.merged += other.merged;
        self.rules += other.rules;
        self.renamed += other.renamed;
        self.fixed += other.fixed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up() {
        let mut a = MergeApplied {
            merged: 1,
            ..Default::default()
        };
        a.add(&MergeApplied {
            merged: 2,
            rules: 3,
            renamed: 1,
            fixed: 1,
        });
        assert_eq!(
            a,
            MergeApplied {
                merged: 3,
                rules: 3,
                renamed: 1,
                fixed: 1
            }
        );
    }
}
