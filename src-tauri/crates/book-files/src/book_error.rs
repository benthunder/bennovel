use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum BookError {
    #[error("{0} files are not supported yet")]
    NotYet(&'static str),
    #[error("cannot open file: {0}")]
    Io(#[from] std::io::Error),
    #[error("cannot read book: {0}")]
    Parse(String),
    #[error("PDF support is unavailable: {0}")]
    PdfUnavailable(String),
    #[error("section {0} does not exist")]
    NoSection(usize),
    #[error("book {0} is not open")]
    NotOpen(u32),
    #[error("picture {0} is not in this book")]
    NoImage(String),
}

impl Serialize for BookError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl From<bennovel_core::shared::AppError> for BookError {
    fn from(e: bennovel_core::shared::AppError) -> Self {
        BookError::Parse(e.to_string())
    }
}
