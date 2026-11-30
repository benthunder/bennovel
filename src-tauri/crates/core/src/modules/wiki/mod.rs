//! A book's wiki: entries (characters, places, ...), their relations and notes.

mod dto;
mod ports;
mod service;

pub use dto::{BookWiki, WikiEntry, WikiMeta, WikiNote, WikiRelation, RAW};
pub use ports::WikiRepo;
pub use service::WikiService;
