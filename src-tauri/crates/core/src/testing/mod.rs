//! Fakes shared by all tests (also other crates', with feature `testing`).
//! Never define a fake inside one test file.

mod fake_chat;
mod fake_replace_rules_repo;
mod fake_tool;

pub use fake_chat::FakeChat;
pub use fake_replace_rules_repo::FakeReplaceRulesRepo;
pub use fake_tool::FakeTool;
