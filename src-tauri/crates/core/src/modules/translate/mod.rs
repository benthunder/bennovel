//! Translating a book's chapters with the user's LLM.

mod chapter_hooks;
mod chapter_service;
mod dto;
pub mod flows;
pub mod langs;
pub mod parts;
mod passage_service;
mod ports;
mod queue_service;
pub mod queue_tally;
pub mod reply_text;
mod repo_part_store;
mod settings_service;
mod translation_service;

pub use chapter_hooks::{ChapterHooks, OnStage};
pub use chapter_service::ChapterService;
pub use dto::{
    AiDraft, AiJob, AiParallel, BookProgress, ChapterRequest, ChapterVersion, DraftPart, DraftText,
    JobRow, Mark, MemoryAt, Mode, Passage, PassageRequest, Prefs, PublishedText, QueueProgress,
    SavedText, SourceText, Stage, Translated, Version,
};
pub use passage_service::PassageService;
pub use ports::{AiQueueRepo, BookMemory, PartCacheRepo, TranslateSettingsRepo, TranslationRepo};
pub use queue_service::AiQueueService;
pub use repo_part_store::RepoPartStore;
pub use settings_service::{
    TranslateSettingsService, PARALLEL_DEFAULT, PARALLEL_MAX, PARALLEL_MIN,
};
pub use translation_service::TranslationService;
