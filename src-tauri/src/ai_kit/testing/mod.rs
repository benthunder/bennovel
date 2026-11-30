//! Fakes shared by all tests; never define a fake inside one test file.

mod fake_chat;
mod fake_tool;
mod seed_book;
mod test_db;

pub use fake_chat::FakeChat;
pub use fake_tool::FakeTool;
pub use seed_book::seed_book;
pub use test_db::test_db;
