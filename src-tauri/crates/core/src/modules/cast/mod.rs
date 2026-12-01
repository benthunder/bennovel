//! The cast of a book as its translations see it: each character's gender and age,
//! and how two characters address each other, raw and as each translation writes it.
//! It comes from the facts the translation requests bring, costs no request of its
//! own, and goes back into later chapters' prompts so the translation stays consistent.

#[allow(clippy::module_inception)] // why: one type per file, named after `Cast`
mod cast;
mod dto;
mod facts;
mod ports;
pub mod prompts;
mod service;

pub use cast::Cast;
pub use dto::{CastAddress, CastPair, CastPerson};
pub use ports::CastRepo;
pub use service::CastService;
