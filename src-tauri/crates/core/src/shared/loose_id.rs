use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// An id as models write it: 3 or "3".
pub fn loose_id<'de, D: Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
    match Value::deserialize(d)? {
        Value::Number(n) => n.as_u64().map(|n| n as usize),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or_else(|| serde::de::Error::custom("id"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Item {
        #[serde(deserialize_with = "loose_id")]
        id: usize,
    }

    #[test]
    fn reads_a_number_or_a_string() {
        let a: Item = serde_json::from_str(r#"{"id":3}"#).unwrap();
        let b: Item = serde_json::from_str(r#"{"id":" 4 "}"#).unwrap();
        assert_eq!((a.id, b.id), (3, 4));
        assert!(serde_json::from_str::<Item>(r#"{"id":"x"}"#).is_err());
    }
}
