use serde::{Deserialize, Serialize};

/// One "find → replace" rule, as the UI sends and gets it.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Rule {
    pub find: String,
    pub replace: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_json_shape_the_ui_uses() {
        let rule = Rule {
            find: "Lin".into(),
            replace: "Lâm".into(),
        };
        let json = serde_json::to_string(&rule).unwrap();
        assert_eq!(json, r#"{"find":"Lin","replace":"Lâm"}"#);
        assert_eq!(serde_json::from_str::<Rule>(&json).unwrap(), rule);
    }
}
