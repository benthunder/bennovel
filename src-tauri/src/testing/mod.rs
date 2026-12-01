//! Test helpers of the app: a library file with a book, and runs through the app's
//! adapters. Never define a helper like these inside one test file.

mod fake_file_book;
mod import;
mod scanned_book;
mod test_book;
mod test_llm;
mod test_rules;
mod translate_runs;
mod wiki_prompt;

pub use fake_file_book::fake_folder;
pub use import::import;
pub use scanned_book::ScannedBook;
pub use test_book::book;
pub use test_llm::{llm_config, save_llm, saved_llm};
pub use test_rules::{rules_of, set_rules};
pub use translate_runs::{passage, passage_req, published, read_texts, req, run, run_with};
pub use wiki_prompt::wiki_prompt;
