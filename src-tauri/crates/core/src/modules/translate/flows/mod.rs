//! The translation's AI flows: prompts, a chapter's steps and a passage's.

mod chapter_flow;
mod chapter_state;
mod passage_flow;
mod passage_state;
pub mod prompts;

pub use chapter_flow::{chapter_flow, ChapterDeps, STATE};
pub use chapter_state::ChapterState;
pub use passage_flow::passage_flow;
pub use passage_state::PassageState;
