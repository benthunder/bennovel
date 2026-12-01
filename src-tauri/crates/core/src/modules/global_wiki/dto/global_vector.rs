/// A live row with its source's vector, for the search of a text.
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalVector {
    pub source: String,
    pub dest: String,
    pub kind: String,
    pub extra_info: String,
    pub vector: Vec<f32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_value() {
        let v = GlobalVector {
            source: "a".into(),
            dest: "b".into(),
            kind: "term".into(),
            extra_info: String::new(),
            vector: vec![1.0],
        };
        assert_eq!(v.clone(), v);
    }
}
