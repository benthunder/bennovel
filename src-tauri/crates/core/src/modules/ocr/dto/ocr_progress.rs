/// How far a book's scanned pages were checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcrProgress {
    /// The next chapter index (0-based) to check.
    At(usize),
    Done,
}

const DONE: &str = "done";

impl OcrProgress {
    /// As kept in the library (`done` or the index).
    pub fn value(self) -> String {
        match self {
            Self::At(i) => i.to_string(),
            Self::Done => DONE.into(),
        }
    }

    /// From a kept value; anything unreadable counts as checked.
    pub fn parse(value: &str) -> Self {
        value.parse().map(Self::At).unwrap_or(Self::Done)
    }

    /// After chapter `index` of `chapters`.
    pub fn after(index: usize, chapters: usize) -> Self {
        match index + 1 >= chapters {
            true => Self::Done,
            false => Self::At(index + 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_value() {
        assert_eq!(
            OcrProgress::parse(&OcrProgress::At(4).value()),
            OcrProgress::At(4)
        );
        assert_eq!(OcrProgress::parse("done"), OcrProgress::Done);
        assert_eq!(OcrProgress::after(0, 2), OcrProgress::At(1));
        assert_eq!(OcrProgress::after(1, 2), OcrProgress::Done);
    }
}
