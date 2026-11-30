use rusqlite::Connection;

/// A library file with one English book (id 1) of two chapters (ids 10 and 11, the
/// first with a picture between two paragraphs), its wiki off.
pub fn book(name: &str) -> (Connection, i64) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("bennovel-ai-{name}-{nanos}"));
    let conn = crate::library::db::open(&dir.join("lib.sqlite3")).unwrap();
    conn.execute_batch(
        "insert into authors (id, slug, name) values (1, 'a', 'A');
         insert into novels (id, slug, author_id, original_lang, chapter_count, book_key) values (1, 'b', 1, 'en', 2, 'k');
         insert into novel_translations (novel_id, lang, title) values (1, 'en', 'Book');
         insert into chapters (id, novel_id, number) values (10, 1, 1), (11, 1, 2);
         insert into chapter_translations (chapter_id, lang, source, state, title, content) values
           (10, 'en', 'original', 'published', 'Chapter 1', 'Once upon a time.\n\n\u{FFFC}pic1\n\nThe end.'),
           (11, 'en', 'original', 'published', 'Chapter 2', 'Second chapter.');
         insert into wiki_books (novel_id, auto) values (1, 0);",
    )
    .unwrap();
    (conn, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_a_book_of_two_chapters() {
        let (conn, novel) = book("test-book");
        let n: i64 = conn
            .query_row(
                "select count(*) from chapters where novel_id = ?1",
                [novel],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
    }
}
