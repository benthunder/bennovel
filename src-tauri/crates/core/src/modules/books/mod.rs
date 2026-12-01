//! The user's on-device library: import, list, progress, details and removal of books.

mod cover_key;
mod dto;
mod import_service;
mod ports;
mod read_service;
mod service;

pub use cover_key::COVER_KEY;
pub use dto::{
    BookEdit, ImportChapter, ImportSection, LastRead, LibraryBook, NewBook, Picture, StoredBook,
    StoredChapter,
};
pub use import_service::ImportService;
pub use ports::{BooksRepo, ImportRepo, ImportSource, OriginalFiles, ShelfRepo};
pub use read_service::ReadService;
pub use service::BooksService;
