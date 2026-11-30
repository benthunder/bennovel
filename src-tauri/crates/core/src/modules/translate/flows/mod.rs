//! The translation's AI flows: prompts and the chapter's steps.

mod chapter_flow;
mod chapter_state;
pub mod prompts;

pub use chapter_flow::{chapter_flow, ChapterDeps, STATE};
pub use chapter_state::ChapterState;
