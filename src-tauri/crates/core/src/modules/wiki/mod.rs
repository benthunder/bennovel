//! A book's wiki: entries (characters, places, ...), their relations and notes.

mod dto;
pub mod name_rules;
mod ports;
pub mod relation_kind;
mod service;

pub use dto::{BookWiki, NewRelation, WikiEntry, WikiMeta, WikiNote, WikiRelation, RAW, WIKI_LANG};
pub use ports::{NameIndex, WikiRepo};
pub use service::WikiService;
