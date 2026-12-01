use super::Stage;
use serde::Serialize;

/// The chapter being translated: which one, the flow step it is in, and how many of
/// its parts are back from the LLM (translate and rewrite only).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub novel_id: i64,
    pub lang: String,
    pub style: String,
    /// The chapter, 0-based in reading order.
    pub index: i64,
    pub stage: Stage,
    pub parts_done: usize,
    pub parts_total: usize,
}

impl Live {
    pub fn is(&self, novel_id: i64, index: i64) -> bool {
        self.novel_id == novel_id && self.index == index
    }
}
