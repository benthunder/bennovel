use serde::{Deserialize, Serialize};

/// How a book is translated besides language and style (`ai_book_prefs`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    pub genre: String,
    pub instructions: String,
}

/// How many parts of a chapter go to the LLM at the same time, with its range.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiParallel {
    pub value: usize,
    pub default: usize,
    pub min: usize,
    pub max: usize,
}

/// Whether the AI translated a chapter or rewrote a text already in its language.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Translate,
    Rewrite,
}

/// What to do with one chapter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterRequest {
    pub novel_id: i64,
    pub chapter_id: i64,
    /// en or vi.
    pub lang: String,
    /// literal, natural, literary or casual.
    pub style: String,
    /// Keep the book's glossary names.
    pub glossary: bool,
}

/// A step of a chapter's translation, as the app shows where a chapter is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Detect,
    Recall,
    Translate,
    Rewrite,
    Save,
    Learn,
}

/// Whose memory a text is translated with: the book, the chapter, the target language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryAt {
    pub novel_id: i64,
    pub chapter_id: i64,
    pub lang: String,
}

/// What the reader asked to translate right away: the paragraphs it selected, by their
/// place in the list it shows (`shown`), into `lang` and `style`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassageRequest {
    pub novel_id: i64,
    pub chapter_id: i64,
    pub lang: String,
    pub style: String,
    pub glossary: bool,
    /// Indexes in the list of paragraphs the reader shows.
    pub shown: Vec<usize>,
    /// The reader shows the AI text in `lang` and `style` (else the raw text).
    pub from_ai: bool,
}

/// A passage translated: each paragraph with the position of the raw block it
/// translates, and whether it was written into the chapter's AI text.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Passage {
    pub positions: Vec<i64>,
    pub paragraphs: Vec<String>,
    pub saved: bool,
}

/// One chapter waiting in the AI queue (`ai_jobs`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiJob {
    pub id: i64,
    pub novel_id: i64,
    pub chapter_id: i64,
    pub lang: String,
    pub style: String,
    pub glossary: bool,
}

impl AiJob {
    /// What the chapter flow is asked to do for it.
    pub fn request(&self) -> ChapterRequest {
        ChapterRequest {
            novel_id: self.novel_id,
            chapter_id: self.chapter_id,
            lang: self.lang.clone(),
            style: self.style.clone(),
            glossary: self.glossary,
        }
    }
}

/// A queue row as `tally` counts it.
#[derive(Debug, Clone, PartialEq)]
pub struct JobRow {
    pub novel_id: i64,
    pub lang: String,
    pub style: String,
    pub status: String,
    pub error: Option<String>,
    pub created_at: i64,
}

/// One queue request's state: per book, language and style.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QueueProgress {
    pub novel_id: i64,
    pub lang: String,
    pub style: String,
    pub total: i64,
    pub done: i64,
    pub failed: i64,
    pub queued: i64,
    pub running: i64,
    pub paused: i64,
    /// Why the queue is waiting (a paused chapter's error), else a failed one's.
    pub error: Option<String>,
}

/// A request of any book that still has chapters to do, with the book's title.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BookProgress {
    #[serde(flatten)]
    pub progress: QueueProgress,
    pub title: String,
}

/// A chapter as the reader shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Translated {
    pub title: String,
    pub paragraphs: Vec<String>,
    pub mode: Mode,
    pub model: Option<String>,
}

/// A published AI text as stored, with the language the book is written in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PublishedText {
    pub title: String,
    pub paragraphs: Vec<String>,
    pub model: Option<String>,
    pub source_lang: String,
}

/// A draft as stored: its title, and each paragraph back with the position of the raw
/// block it translates.
pub type DraftText = (String, Vec<(i64, String)>);

/// The draft of a chapter being translated: the parts back so far, to read while the
/// rest comes.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiDraft {
    pub title: String,
    pub paragraphs: Vec<String>,
    /// Where each paragraph goes in the chapter: the position of the raw block it
    /// translates, so the reader can put each one in place as it comes.
    pub positions: Vec<i64>,
}

/// AI versions of a book: per language and style, how many chapters have one.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub lang: String,
    pub style: String,
    pub chapters: i64,
}

/// One AI version of a chapter, for the marks in the reader and the chapter lists.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    /// The chapter's place in reading order (0-based).
    pub index: i64,
    pub lang: String,
    pub style: String,
    pub model: Option<String>,
}

/// One AI version of a chapter: its language and style.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ChapterVersion {
    pub chapter_id: i64,
    pub lang: String,
    pub style: String,
}

/// A chapter's own text (the original, or a human one; never an AI result): its title
/// and blocks, each with its position.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceText {
    pub title: String,
    pub blocks: Vec<(i64, String)>,
}

impl SourceText {
    /// The blocks as one text, a blank line between them.
    pub fn content(&self) -> String {
        let blocks: Vec<&str> = self.blocks.iter().map(|(_, p)| p.as_str()).collect();
        blocks.join("\n\n")
    }
}

/// A whole AI text to publish: one paragraph per block of the original, an entry's
/// index being its position.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavedText {
    pub at: ChapterVersion,
    pub title: String,
    pub paragraphs: Vec<String>,
    pub word_count: i64,
    pub model: String,
}

/// Paragraphs back from one part of a chapter being translated, kept as its draft.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftPart {
    pub at: ChapterVersion,
    /// Stands in until the chapter is published with its own.
    pub title: String,
    /// The position of the first block.
    pub start: usize,
    pub blocks: Vec<String>,
    /// The original's pictures with their positions, put in with the first part.
    pub pictures: Vec<(usize, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parallel_setting_goes_out_in_camel_case() {
        let p = AiParallel {
            value: 3,
            default: 3,
            min: 1,
            max: 10,
        };
        let v = serde_json::to_value(p).unwrap();
        assert_eq!(v["default"], 3);
        let prefs: Prefs = serde_json::from_str(r#"{"genre":"","instructions":"x"}"#).unwrap();
        assert_eq!(prefs.instructions, "x");
    }

    #[test]
    fn a_mode_goes_out_in_lowercase() {
        assert_eq!(serde_json::to_value(Mode::Rewrite).unwrap(), "rewrite");
    }

    #[test]
    fn a_source_text_joins_its_blocks() {
        let text = SourceText {
            title: "T".into(),
            blocks: vec![(0, "a".into()), (2, "b".into())],
        };
        assert_eq!(text.content(), "a\n\nb");
    }
}
