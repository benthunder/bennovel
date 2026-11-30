use crate::modules::wiki::recall_service;
use rusqlite::Connection;
use std::path::Path;

/// The names part of a Vietnamese translation prompt for `text`, from the book's wiki.
pub fn wiki_prompt(conn: &Connection, novel_id: i64, text: &str) -> String {
    let path = Path::new(conn.path().unwrap());
    crate::shared::block_on_library(path, |db| async move {
        recall_service(db, path).recall(novel_id, text, "vi").await
    })
    .expect("recall")
    .prompt(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_wiki_adds_nothing() {
        let (conn, novel) = crate::testing::book("wiki-prompt");
        assert_eq!(wiki_prompt(&conn, novel, "林动"), "");
    }
}
