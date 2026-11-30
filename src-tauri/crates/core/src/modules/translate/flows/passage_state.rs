use crate::modules::translate::{ChapterVersion, MemoryAt, PassageRequest};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A passage flow's state: what its steps read and write.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassageState {
    pub req: PassageRequest,
    /// The raw blocks' positions, one per paragraph of `paras`.
    pub positions: Vec<i64>,
    pub paras: Vec<String>,
    /// The end of the paragraph before the passage, as context.
    pub before: Option<String>,
    pub terms: Vec<(String, String)>,
    pub genre: String,
    pub instructions: String,
    /// What the book's memory recalled for the passage (`BookMemory::recall`).
    pub notes: Value,
    pub out: Vec<String>,
    pub saved: bool,
}

impl PassageState {
    pub fn at(&self) -> MemoryAt {
        MemoryAt {
            novel_id: self.req.novel_id,
            chapter_id: self.req.chapter_id,
            lang: self.req.lang.clone(),
        }
    }

    pub fn version(&self) -> ChapterVersion {
        ChapterVersion {
            chapter_id: self.req.chapter_id,
            lang: self.req.lang.clone(),
            style: self.req.style.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_its_version_and_memory() {
        let state = PassageState {
            req: PassageRequest {
                novel_id: 1,
                chapter_id: 2,
                lang: "vi".into(),
                style: "natural".into(),
                glossary: false,
                shown: vec![0],
                from_ai: false,
            },
            positions: Vec::new(),
            paras: Vec::new(),
            before: None,
            terms: Vec::new(),
            genre: String::new(),
            instructions: String::new(),
            notes: Value::Null,
            out: Vec::new(),
            saved: false,
        };
        assert_eq!((state.at().novel_id, state.version().chapter_id), (1, 2));
    }
}
