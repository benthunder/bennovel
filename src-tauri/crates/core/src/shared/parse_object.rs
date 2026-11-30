/// The JSON object anywhere in a model's reply.
pub fn parse_object<T: serde::de::DeserializeOwned>(reply: &str) -> Option<T> {
    let (a, b) = (reply.find('{')?, reply.rfind('}')?);
    serde_json::from_str(reply.get(a..=b)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn finds_the_object_inside_text() {
        let v: Value = parse_object("Sure: {\"a\": 1} done").unwrap();
        assert_eq!(v["a"], 1);
        assert!(parse_object::<Value>("no json").is_none());
    }
}
