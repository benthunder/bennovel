use super::Live;
use std::path::PathBuf;

/// A chapter being translated now (see `RunBoard::running`).
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub db: PathBuf,
    pub live: Live,
    /// The book's title for a chapter from the reader; None for the queue's chapter.
    pub manual_title: Option<String>,
}
