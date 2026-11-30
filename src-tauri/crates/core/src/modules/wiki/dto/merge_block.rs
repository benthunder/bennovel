/// One block of a book's AI merge run: the entries asked about in one request.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeBlock {
    pub novel_id: i64,
    pub idx: i64,
    pub uids: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_value() {
        let b = MergeBlock {
            novel_id: 1,
            idx: 0,
            uids: vec!["a".into()],
        };
        assert_eq!(b.clone(), b);
    }
}
