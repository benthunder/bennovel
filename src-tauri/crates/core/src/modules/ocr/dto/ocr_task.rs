use super::OcrPage;
use serde::Serialize;

/// A chapter with scanned pages, for the app to read.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OcrTask {
    pub novel_id: i64,
    pub title: String,
    /// Chapter (0-based) whose pages are listed.
    pub index: usize,
    pub chapters: usize,
    pub pages: Vec<OcrPage>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let t = OcrTask {
            novel_id: 7,
            title: "Sách".into(),
            index: 1,
            chapters: 2,
            pages: vec![],
        };
        let v = serde_json::to_value(t).unwrap();
        assert_eq!(v["novelId"], 7);
        assert_eq!(v["chapters"], 2);
    }
}
