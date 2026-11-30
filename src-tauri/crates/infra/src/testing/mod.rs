//! Shared test database and seeds (also other crates', with feature `testing`).

mod seed_book;
mod test_db;

pub use seed_book::seed_book;
pub use test_db::test_db;
