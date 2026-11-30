/// What a chapter's translation found for the wiki (`AiAnswer` replies), in one language.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptFacts {
    pub chapter_id: i64,
    pub lang: String,
    pub found: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_value() {
        let f = KeptFacts {
            chapter_id: 1,
            lang: "vi".into(),
            found: vec!["{}".into()],
        };
        assert_eq!(f.clone(), f);
    }
}
