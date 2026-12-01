//! A book's wiki: entries (characters, places, ...), their relations and notes.

mod dto;
pub mod entry_kind;
pub mod flows;
mod found_names;
pub mod junk_entries;
mod learn_input;
mod learn_service;
mod load_entry_merge;
mod load_records;
mod mentioned;
pub mod merge_groups;
mod merge_queue_service;
mod merge_records;
pub mod merge_rules;
mod merge_service;
pub mod merge_sets;
mod missing_words;
pub mod name_rules;
pub mod noun_rules;
mod ports;
pub mod prompt_lines;
mod recall_service;
mod relate;
pub mod relation_kind;
mod rename_words;
mod retranslate_service;
mod retranslate_text;
mod save_user_entry;
mod search_entries;
mod service;
mod skip_key;
pub mod spelling;
mod store_user_entry;
pub mod tools;
mod translate_batches;
mod translate_section;
mod translate_service;
mod vi_names;
mod wiki_upgrade_service;

pub use dto::{
    AiAnswer, AiEntry, AiRelation, AllowedMerge, BookWiki, EntryFields, EntryMerge, JunkEntry,
    JunkReason, KeptFacts, Ladder, MergeAnswer, MergeApplied, MergeBlock, MergeGroup,
    MergeGroupPick, MergePick, MergeReason, MergeRun, MergeSuggestion, NearName, NearRelation,
    NewRelation, Paragraph, Passage, RawName, RetranslateKeep, RetranslateKept,
    RetranslateProposal, RetranslateTarget, TranslatedEntry, TranslatedRelation, WikiEntry,
    WikiEntryInput, WikiMeta, WikiNote, WikiRecall, WikiRelation, WikiTranslated, RAW, SHORT_ID,
    WIKI_LANG,
};
pub use found_names::found_names;
pub use learn_input::CONTEXT_ENTRIES;
pub use learn_service::WikiLearnService;
pub use merge_queue_service::WikiMergeQueueService;
pub use merge_records::MergeRecords;
pub use merge_service::WikiMergeService;
pub use ports::{
    ChapterFactsRepo, MergeQueueRepo, NameIndex, PassageRepo, TranslationRewriter,
    WikiBookSettings, WikiEntryStore, WikiMergeStore, WikiReader, WikiRelationStore, WikiRepo,
    WikiUpgradeRepo,
};
pub use recall_service::WikiRecallService;
pub use rename_words::RenameWords;
pub use retranslate_service::RetranslateService;
pub use service::WikiService;
pub use skip_key::skip_key;
pub use translate_section::TranslateSection;
pub use translate_service::WikiTranslateService;
pub use vi_names::names_in_vi;
pub use wiki_upgrade_service::WikiUpgradeService;
