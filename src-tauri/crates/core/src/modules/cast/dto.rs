use serde::{Deserialize, Serialize};

/// One pair's forms of address, raw and in the prompt's language.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CastPair {
    pub from: String,
    pub to: String,
    pub self_raw: String,
    pub calls_raw: String,
    pub tone: String,
    pub self_term: Option<String>,
    pub calls: Option<String>,
}

/// A character as a chapter's facts describe them; empty words say nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct CastPerson {
    pub name: String,
    pub gender: String,
    pub age: String,
}

/// How `from` speaks to `to`: what they call themself and the other, and the tone
/// (raw only).
#[derive(Debug, Clone, PartialEq)]
pub struct CastAddress {
    pub from: String,
    pub to: String,
    pub self_term: String,
    pub other_term: String,
    pub tone: String,
}
