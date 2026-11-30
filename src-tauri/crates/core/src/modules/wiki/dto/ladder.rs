use serde::{Deserialize, Serialize};

/// One ladder of levels (cultivation, alchemy…): its levels lowest first.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Ladder {
    pub system: String,
    pub uids: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_as_json() {
        let l = Ladder {
            system: "Tu luyện".into(),
            uids: vec!["a".into()],
        };
        let back: Ladder = serde_json::from_value(serde_json::to_value(&l).unwrap()).unwrap();
        assert_eq!(back, l);
    }
}
