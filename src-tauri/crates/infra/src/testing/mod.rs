//! Shared test database and seeds (also other crates', with feature `testing`).

mod genre_terms_db;
mod seed_book;
mod seed_chapter_text;
mod seed_chapters;
mod seed_segment;
mod seed_translation;
mod seed_wiki;
mod serve_http;
mod test_db;

pub use genre_terms_db::{genre_terms_db, genre_terms_path, GENRE_DATA};
pub use seed_book::seed_book;
pub use seed_chapter_text::seed_chapter_text;
pub use seed_chapters::seed_chapters;
pub use seed_segment::seed_segment;
pub use seed_translation::seed_translation;
pub use seed_wiki::{seed_wiki_entry, seed_wiki_note, seed_wiki_relation, wiki_entry_row};
pub use serve_http::serve_http;
pub use test_db::test_db;
