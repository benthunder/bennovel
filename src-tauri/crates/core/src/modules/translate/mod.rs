//! Translating a book's chapters with the user's LLM.

mod chapter_hooks;
mod chapter_service;
mod dto;
pub mod flows;
pub mod langs;
mod live;
mod manual;
mod manual_run;
pub mod parts;
mod passage_service;
mod ports;
mod queue_events;
mod queue_service;
pub mod queue_tally;
mod queue_turn;
mod queue_worker;
pub mod reply_text;
mod repo_part_store;
mod run_board;
mod running;
mod settings_service;
mod translation_service;

pub use chapter_hooks::{ChapterHooks, OnStage};
pub use chapter_service::ChapterService;
pub use dto::{
    AiDraft, AiJob, AiParallel, BookProgress, ChapterRequest, ChapterVersion, DraftPart, DraftText,
    JobRow, Mark, MemoryAt, Mode, Passage, PassageRequest, Prefs, PublishedText, QueueProgress,
    SavedText, SourceText, Stage, Translated, Version,
};
pub use live::Live;
pub use manual::Manual;
pub use passage_service::PassageService;
pub use ports::{AiQueueRepo, BookMemory, PartCacheRepo, TranslateSettingsRepo, TranslationRepo};
pub use queue_events::{OnBegin, OnStarted, QueueEvents};
pub use queue_service::AiQueueService;
pub use queue_turn::QueueTurn;
pub use queue_worker::QueueWorker;
pub use repo_part_store::RepoPartStore;
pub use run_board::RunBoard;
pub use running::Running;
pub use settings_service::{
    TranslateSettingsService, PARALLEL_DEFAULT, PARALLEL_MAX, PARALLEL_MIN,
};
pub use translation_service::TranslationService;
