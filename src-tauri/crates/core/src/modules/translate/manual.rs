use super::Live;
use serde::Serialize;

/// A chapter translated now from the reader (not through the queue): where it is in
/// the flow, and the error it ended with, kept until the user tries it again or
/// clears it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Manual {
    #[serde(flatten)]
    pub live: Live,
    pub title: String,
    pub glossary: bool,
    pub error: Option<String>,
    /// Stopped by the user: it stays on the panel with the parts it has, to carry on
    /// or remove.
    pub stopped: bool,
}
