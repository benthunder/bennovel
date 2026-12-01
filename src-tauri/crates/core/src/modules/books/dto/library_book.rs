use super::LastRead;
use serde::Serialize;

/// A book in the library list.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryBook {
    pub novel_id: i64,
    pub title: String,
    /// None for books whose author is not known.
    pub author: Option<String>,
    pub description: String,
    pub lang: String,
    pub format: Option<String>,
    pub source_name: Option<String>,
    pub chapter_count: i64,
    pub created_at: String,
    /// A cover picture was found in the book (served as `bookimg:` `cover/{id}/{user}`).
    pub has_cover: bool,
    pub last_read: Option<LastRead>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_json_shape_the_ui_uses() {
        let book = LibraryBook {
            novel_id: 1,
            title: "T".into(),
            author: None,
            description: String::new(),
            lang: "vi".into(),
            format: Some("epub".into()),
            source_name: None,
            chapter_count: 3,
            created_at: "c".into(),
            has_cover: true,
            last_read: None,
        };
        let json = serde_json::to_value(&book).unwrap();
        assert_eq!(json["novelId"], 1);
        assert_eq!(json["hasCover"], true);
        assert_eq!(json["chapterCount"], 3);
        assert!(json["lastRead"].is_null());
    }
}
