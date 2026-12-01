use bennovel_book_files::BookInfo;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedLibraryBook {
    pub book: BookInfo,
    pub novel_id: i64,
    /// Language guessed from the text (en, vi, zh or ko).
    pub lang: String,
    /// Section to start at and scroll position in it.
    pub index: usize,
    pub progress: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use bennovel_book_files::BookFormat;

    #[test]
    fn serializes_in_camel_case() {
        let opened = OpenedLibraryBook {
            book: BookInfo {
                id: 1,
                format: BookFormat::Txt,
                title: None,
                sections: vec![],
                page_images: false,
            },
            novel_id: 2,
            lang: "vi".into(),
            index: 0,
            progress: 0.0,
        };
        assert_eq!(serde_json::to_value(&opened).unwrap()["novelId"], 2);
    }
}
