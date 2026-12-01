//! The user's on-device library: import, list, progress, details and removal of books.

mod dto;
mod import_service;
mod ports;
mod service;

pub use dto::{BookEdit, ImportChapter, ImportSection, LastRead, LibraryBook, NewBook, Picture};
pub use import_service::ImportService;
pub use ports::{BooksRepo, ImportRepo, ImportSource, OriginalFiles};
pub use service::BooksService;
