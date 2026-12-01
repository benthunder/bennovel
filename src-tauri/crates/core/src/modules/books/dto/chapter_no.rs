use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// A chapter's number as the book shows it: `major.minor`, "1.2" for a chapter added
/// after chapter 1. Ordered by major then minor, so "1.10" comes after "1.9".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChapterNo {
    pub major: i64,
    pub minor: i64,
}

impl ChapterNo {
    pub fn new(major: i64, minor: i64) -> Self {
        Self { major, minor }
    }

    /// "12", "1.2" or "1.10"; None for anything else.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let (major, minor) = s.split_once('.').unwrap_or((s, "0"));
        let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
        if !digits(major) || !digits(minor) {
            return None;
        }
        Some(Self::new(major.parse().ok()?, minor.parse().ok()?))
    }

    /// A number read off a book file (12.0, 12.5).
    pub fn from_f64(n: f64) -> Option<Self> {
        (n.is_finite() && n >= 0.0)
            .then(|| Self::parse(&n.to_string()))
            .flatten()
    }
}

impl fmt::Display for ChapterNo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.minor {
            0 => write!(f, "{}", self.major),
            m => write!(f, "{}.{m}", self.major),
        }
    }
}

impl Serialize for ChapterNo {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ChapterNo {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("bad chapter number {s}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_shows_whole_and_sub_numbers() {
        for s in ["12", "1.2", "1.10"] {
            assert_eq!(ChapterNo::parse(s).unwrap().to_string(), s);
        }
        assert_eq!(ChapterNo::parse(" 3.0 ").unwrap().to_string(), "3");
        for bad in ["", "a", "1.", ".2", "-1", "1.2.3"] {
            assert_eq!(ChapterNo::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn orders_sub_numbers_after_their_chapter() {
        let n = |s| ChapterNo::parse(s).unwrap();
        assert!(n("1") < n("1.2") && n("1.2") < n("1.10") && n("1.10") < n("2"));
    }

    #[test]
    fn reads_file_numbers_and_goes_through_json_as_text() {
        assert_eq!(ChapterNo::from_f64(12.0), Some(ChapterNo::new(12, 0)));
        assert_eq!(ChapterNo::from_f64(12.5), Some(ChapterNo::new(12, 5)));
        assert_eq!(ChapterNo::from_f64(-1.0), None);
        let json = serde_json::to_string(&ChapterNo::new(1, 2)).unwrap();
        assert_eq!(json, "\"1.2\"");
        assert_eq!(
            serde_json::from_str::<ChapterNo>(&json).unwrap(),
            ChapterNo::new(1, 2)
        );
    }
}
