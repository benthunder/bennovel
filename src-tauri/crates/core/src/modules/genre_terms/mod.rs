//! The shared terms the AI translation must write one way, whatever the book: sects,
//! places, famous people, realms, titles ("Võ Đang tông" → "Võ Đang phái",
//! "Sichuan" / "사천" → "Tứ Xuyên"). Unlike a book's own glossary, these come with the
//! app as TSV files (`GenreData`), kept in a store built from them.
//!
//! Before a chapter's part goes to the LLM, the part gets only the terms it names
//! (`GenreTerms::prompt`). Latin-script spellings also have a vector of their letter
//! trigrams, so a chapter's phrase spelled another way ("Vo Dang Tong", "Wu-dang Sect")
//! counts as that term for the chapter (`GenreTermsService::near`). Chinese, Japanese
//! and Korean spellings are matched exactly only.

mod dto;
mod ports;
mod prompts;
mod scan;
mod service;
pub mod tsv;

pub use dto::{GenreData, GenreSource, GenreTerms, OrgKind, TermRow};
pub use ports::GenreTermsStore;
pub use service::{GenreTermsService, GLOBAL};
