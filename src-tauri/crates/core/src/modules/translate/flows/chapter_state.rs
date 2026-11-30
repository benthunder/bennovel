use crate::modules::translate::{ChapterRequest, ChapterVersion, MemoryAt, Mode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A chapter flow's state: what its steps read and write.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterState {
    pub req: ChapterRequest,
    pub mode: Option<Mode>,
    /// The book's glossary: (term, name to use).
    pub terms: Vec<(String, String)>,
    /// The book's genre (`GENRES`, or '') and the user's own extra instructions.
    pub genre: String,
    pub instructions: String,
    /// What the book's memory recalled for the chapter (`BookMemory::recall`).
    pub notes: Value,
    pub title: String,
    pub paragraphs: Vec<String>,
    pub out_title: String,
    /// One entry per paragraph; a picture stays where it is.
    pub out: Vec<String>,
    /// The wiki facts each request found in its part, one JSON object per part.
    pub found: Vec<String>,
    /// Parts sent to the LLM at the same time.
    pub parallel: usize,
}

impl ChapterState {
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
        let state = ChapterState {
            req: ChapterRequest {
                novel_id: 1,
                chapter_id: 2,
                lang: "vi".into(),
                style: "natural".into(),
                glossary: false,
            },
            mode: None,
            terms: Vec::new(),
            genre: String::new(),
            instructions: String::new(),
            notes: Value::Null,
            title: String::new(),
            paragraphs: Vec::new(),
            out_title: String::new(),
            out: Vec::new(),
            found: Vec::new(),
            parallel: 1,
        };
        assert_eq!((state.at().chapter_id, state.at().novel_id), (2, 1));
        assert_eq!(state.version().style, "natural");
    }
}
