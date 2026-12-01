//! The user's own wiki for every book: source → dest pairs per language pair.

mod dto;
mod ports;
mod service;

pub use dto::{GlobalEntry, GlobalFields, GlobalHits, GlobalInput, GlobalVector, GLOBAL_TYPES};
pub use ports::GlobalWikiRepo;
pub use service::GlobalWikiService;
