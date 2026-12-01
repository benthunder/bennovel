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

impl LastRead {
    /// Where to open a book of `sections` sections: here, or its start when this
    /// place is gone (the book has fewer sections now).
    pub fn resume_in(last: Option<&LastRead>, sections: usize) -> (usize, f64) {
        last.filter(|l| l.index < sections)
            .map_or((0, 0.0), |l| (l.index, l.progress))
    }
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

    #[test]
    fn resumes_where_it_was_left_while_that_section_is_there() {
        let last = LastRead {
            index: 4,
            progress: 0.3,
            last_read_at: "t".into(),
        };
        assert_eq!(LastRead::resume_in(Some(&last), 10), (4, 0.3));
        assert_eq!(LastRead::resume_in(Some(&last), 3), (0, 0.0));
        assert_eq!(LastRead::resume_in(None, 3), (0, 0.0));
    }
}
