//! A book's wiki: entries (characters, places, ...), their relations and notes.

mod dto;
pub mod entry_kind;
pub mod name_rules;
mod ports;
pub mod relation_kind;
mod service;
mod skip_key;

pub use dto::{
    BookWiki, EntryFields, NewRelation, WikiEntry, WikiEntryInput, WikiMeta, WikiNote,
    WikiRelation, RAW, WIKI_LANG,
};
pub use ports::{NameIndex, TranslationRewriter, WikiRepo};
pub use service::WikiService;
pub use skip_key::skip_key;
