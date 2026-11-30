use serde::{Deserialize, Serialize};

/// How a book is translated besides language and style (`ai_book_prefs`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    pub genre: String,
    pub instructions: String,
}

/// How many parts of a chapter go to the LLM at the same time, with its range.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiParallel {
    pub value: usize,
    pub default: usize,
    pub min: usize,
    pub max: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parallel_setting_goes_out_in_camel_case() {
        let p = AiParallel {
            value: 3,
            default: 3,
            min: 1,
            max: 10,
        };
        let v = serde_json::to_value(p).unwrap();
        assert_eq!(v["default"], 3);
        let prefs: Prefs = serde_json::from_str(r#"{"genre":"","instructions":"x"}"#).unwrap();
        assert_eq!(prefs.instructions, "x");
    }
}
