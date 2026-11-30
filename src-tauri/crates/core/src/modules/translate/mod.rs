//! Translating a book's chapters with the user's LLM.

mod dto;
pub mod flows;
pub mod langs;
mod ports;
pub mod reply_text;
mod settings_service;
mod translation_service;

pub use dto::{
    AiDraft, AiParallel, DraftText, Mark, Mode, Prefs, PublishedText, Translated, Version,
};
pub use ports::{TranslateSettingsRepo, TranslationRepo};
pub use settings_service::{
    TranslateSettingsService, PARALLEL_DEFAULT, PARALLEL_MAX, PARALLEL_MIN,
};
pub use translation_service::TranslationService;
