use serde::Serialize;

/// Where a name stands: the sentences around it in the original and in the translation.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Passage {
    /// The chapter, in reading order from 1.
    pub chapter: i64,
    pub raw: String,
    pub translated: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_the_ui_reads_it() {
        let p = Passage {
            chapter: 2,
            raw: "a".into(),
            translated: "b".into(),
        };
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(
            (v["chapter"].as_i64(), v["translated"].as_str()),
            (Some(2), Some("b"))
        );
    }
}
