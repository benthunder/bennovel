//! A book's wiki: entries (characters, places, ...), their relations and notes.

mod dto;
pub mod entry_kind;
mod learn_service;
pub mod merge_rules;
mod merge_service;
pub mod name_rules;
pub mod noun_rules;
mod ports;
mod relate;
pub mod relation_kind;
mod service;
mod skip_key;
mod vi_names;

pub use dto::{
    AiAnswer, AiEntry, AiRelation, BookWiki, EntryFields, KeptFacts, NewRelation, WikiEntry,
    WikiEntryInput, WikiMeta, WikiNote, WikiRelation, RAW, WIKI_LANG,
};
pub use learn_service::WikiLearnService;
pub use merge_service::WikiMergeService;
pub use ports::{ChapterFactsRepo, NameIndex, TranslationRewriter, WikiRepo};
pub use service::WikiService;
pub use skip_key::skip_key;
pub use vi_names::names_in_vi;
