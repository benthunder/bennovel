use bennovel_core::modules::books::{LastRead, LibraryBook};
use sea_orm::FromQueryResult;

/// One row of the library list query (novel + original-language title + author + history).
#[derive(Debug, FromQueryResult)]
pub struct BookRow {
    pub novel_id: i64,
    pub title: String,
    pub lang: String,
    pub format: Option<String>,
    pub source_name: Option<String>,
    pub chapter_count: i64,
    pub created_at: String,
    pub chapter_number: Option<i64>,
    pub progress: Option<f64>,
    pub last_read_at: Option<String>,
    pub author_slug: String,
    pub author_name: String,
    pub description: String,
    pub has_cover: bool,
}

/// The shared author row of books without one.
const UNKNOWN_AUTHOR: &str = "unknown";

impl From<BookRow> for LibraryBook {
    fn from(r: BookRow) -> Self {
        let last_read = r.chapter_number.map(|n| LastRead {
            index: (n - 1).max(0) as usize,
            progress: r.progress.unwrap_or(0.0),
            last_read_at: r.last_read_at.unwrap_or_default(),
        });
        LibraryBook {
            novel_id: r.novel_id,
            title: r.title,
            author: (r.author_slug != UNKNOWN_AUTHOR).then_some(r.author_name),
            description: r.description,
            lang: r.lang,
            format: r.format,
            source_name: r.source_name,
            chapter_count: r.chapter_count,
            created_at: r.created_at,
            has_cover: r.has_cover,
            last_read,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> BookRow {
        BookRow {
            novel_id: 1,
            title: "T".into(),
            lang: "vi".into(),
            format: None,
            source_name: None,
            chapter_count: 2,
            created_at: "c".into(),
            chapter_number: Some(2),
            progress: Some(0.25),
            last_read_at: Some("t".into()),
            author_slug: UNKNOWN_AUTHOR.into(),
            author_name: "Unknown".into(),
            description: String::new(),
            has_cover: false,
        }
    }

    #[test]
    fn the_unknown_author_reads_as_none() {
        assert_eq!(LibraryBook::from(row()).author, None);
    }

    #[test]
    fn history_becomes_a_0_based_last_read() {
        let last = LibraryBook::from(row()).last_read.unwrap();
        assert_eq!((last.index, last.progress), (1, 0.25));
    }

    #[test]
    fn no_history_means_no_last_read() {
        let book = LibraryBook::from(BookRow {
            chapter_number: None,
            ..row()
        });
        assert_eq!(book.last_read, None);
    }
}
