//! The reader's replace rules ("find → replace"), one list per book and language.

mod dto;
mod ports;
mod service;

pub use dto::Rule;
pub use ports::ReplaceRulesRepo;
pub use service::ReplaceRulesService;
