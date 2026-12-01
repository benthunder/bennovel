//! The user's on-device library: import, list, progress, details and removal of books.

mod book_extensions;
mod cover_key;
mod dto;
mod folder_names;
mod import_service;
mod ports;
mod read_service;
mod service;

pub use book_extensions::{is_book_file, BOOK_EXTENSIONS};
pub use cover_key::COVER_KEY;
pub use dto::{
    BookEdit, ChapterNo, ImportChapter, ImportSection, LastRead, LibraryBook, NewBook, Picture,
    StagedOriginal, StoredBook, StoredChapter,
};
pub use folder_names::{chapter_title, common_parent, common_title, folder_title};
pub use import_service::ImportService;
pub use ports::{BooksRepo, ImportRepo, ImportSource, OriginalFiles, ShelfRepo};
pub use read_service::ReadService;
pub use service::BooksService;
