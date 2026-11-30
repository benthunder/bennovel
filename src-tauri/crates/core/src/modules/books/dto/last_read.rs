use serde::Serialize;

/// Where the reader stopped in a book.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LastRead {
    /// 0-based section index (`chapter_number - 1`).
    pub index: usize,
    /// Scroll position inside the chapter, 0..1.
    pub progress: f64,
    pub last_read_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let last = LastRead {
            index: 2,
            progress: 0.5,
            last_read_at: "t".into(),
        };
        let json = serde_json::to_value(&last).unwrap();
        assert_eq!(json["lastReadAt"], "t");
        assert_eq!(json["index"], 2);
    }
}
