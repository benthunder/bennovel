//! Shared test database and seeds (also other crates', with feature `testing`).

mod seed_book;
mod seed_chapters;
mod test_db;

pub use seed_book::seed_book;
pub use seed_chapters::seed_chapters;
pub use test_db::test_db;
