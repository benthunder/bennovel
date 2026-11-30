use serde::Deserialize;

/// What a translation request found about the cast (after `WIKI_MARK`).
#[derive(Debug, Default, Deserialize)]
pub(super) struct Facts {
    #[serde(default)]
    pub people: Vec<Person>,
    #[serde(default)]
    pub address: Vec<Address>,
}

#[derive(Debug, Deserialize)]
pub(super) struct Person {
    pub name: String,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub age: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct Address {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub self_raw: String,
    #[serde(default)]
    pub calls_raw: String,
    #[serde(default, rename = "self")]
    pub self_term: String,
    #[serde(default)]
    pub calls: String,
    #[serde(default)]
    pub tone: String,
}

/// The JSON object anywhere in a reply part.
pub(super) fn parse(found: &str) -> Option<Facts> {
    let (a, b) = (found.find('{')?, found.rfind('}')?);
    serde_json::from_str(found.get(a..=b)?).ok()
}

/// "unknown" and the like say nothing.
pub(super) fn known(s: &str) -> &str {
    let s = s.trim();
    if s.eq_ignore_ascii_case("unknown") {
        ""
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_object_anywhere_in_a_reply_part() {
        let f = parse(r#"facts: {"people": [{"name": "A", "gender": "unknown"}]} end"#).unwrap();
        assert_eq!(
            (f.people[0].name.as_str(), known(&f.people[0].gender)),
            ("A", "")
        );
        assert!(parse("not json").is_none());
    }
}
