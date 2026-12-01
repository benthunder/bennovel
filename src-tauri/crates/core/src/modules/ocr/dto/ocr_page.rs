use serde::Serialize;

/// One page of a chapter to read.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OcrPage {
    pub page: u32,
    /// The page's own text layer.
    pub text: String,
    /// The text layer is missing: Tesseract should read the picture.
    pub ocr: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_in_camel_case() {
        let p = OcrPage {
            page: 3,
            text: String::new(),
            ocr: true,
        };
        assert_eq!(
            serde_json::to_value(p).unwrap(),
            serde_json::json!({ "page": 3, "text": "", "ocr": true })
        );
    }
}
