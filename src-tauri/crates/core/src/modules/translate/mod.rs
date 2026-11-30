//! Translating a book's chapters with the user's LLM.

mod dto;
pub mod flows;
pub mod langs;
mod ports;
pub mod reply_text;
mod settings_service;

pub use dto::{AiParallel, Prefs};
pub use ports::TranslateSettingsRepo;
pub use settings_service::{
    TranslateSettingsService, PARALLEL_DEFAULT, PARALLEL_MAX, PARALLEL_MIN,
};
