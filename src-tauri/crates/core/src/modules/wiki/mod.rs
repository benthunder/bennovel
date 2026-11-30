//! A book's wiki: entries (characters, places, ...), their relations and notes.

mod dto;
pub mod entry_kind;
pub mod flows;
mod found_names;
mod learn_service;
mod load_records;
pub mod merge_groups;
mod merge_queue_service;
mod merge_records;
pub mod merge_rules;
mod merge_service;
pub mod merge_sets;
pub mod name_rules;
pub mod noun_rules;
mod ports;
mod relate;
pub mod relation_kind;
mod service;
mod skip_key;
mod store_user_entry;
mod vi_names;

pub use dto::{
    AiAnswer, AiEntry, AiRelation, AllowedMerge, BookWiki, EntryFields, EntryMerge, KeptFacts,
    Ladder, MergeAnswer, MergeApplied, MergeBlock, MergeGroup, MergeGroupPick, MergePick,
    MergeReason, MergeRun, MergeSuggestion, NewRelation, RawName, WikiEntry, WikiEntryInput,
    WikiMeta, WikiNote, WikiRelation, RAW, WIKI_LANG,
};
pub use found_names::found_names;
pub use learn_service::WikiLearnService;
pub use merge_queue_service::WikiMergeQueueService;
pub use merge_records::MergeRecords;
pub use merge_service::WikiMergeService;
pub use ports::{ChapterFactsRepo, MergeQueueRepo, NameIndex, TranslationRewriter, WikiRepo};
pub use service::WikiService;
pub use skip_key::skip_key;
pub use vi_names::names_in_vi;
