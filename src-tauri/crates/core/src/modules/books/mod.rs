//! The user's on-device library: list, progress, details and removal of books.

mod dto;
mod ports;
mod service;

pub use dto::{BookEdit, LastRead, LibraryBook};
pub use ports::{BooksRepo, OriginalFiles};
pub use service::BooksService;
