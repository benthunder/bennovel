use bennovel_book_files::SectionMeta;
use bennovel_core::modules::books::LibraryBook;
use serde::Serialize;

/// A library book with its chapter list, for its details page. Nothing stays open.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDetail {
    pub book: LibraryBook,
    pub sections: Vec<SectionMeta>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_a_book_and_its_sections() {
        let json = serde_json::to_value(LibraryDetail {
            book: LibraryBook {
                novel_id: 1,
                title: "T".into(),
                author: None,
                lang: "vi".into(),
                format: None,
                source_name: None,
                chapter_count: 0,
                created_at: String::new(),
                last_read: None,
                description: String::new(),
                has_cover: false,
            },
            sections: vec![],
        })
        .unwrap();
        assert!(json["sections"].as_array().unwrap().is_empty());
    }
}
