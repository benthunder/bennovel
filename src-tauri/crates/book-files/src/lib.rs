//! Offline book reading that keeps only the part being read in memory.
//!
//! A book is split into sections (EPUB: one spine item, PDF/DjVu: a few pages, TXT:
//! ~64 KB, CHM: one page). The file stays on disk; a section is read from it only
//! when the reader reaches it or is about to, and dropped again once the reader has
//! moved away. Formats whose text is compressed or wrapped in markup (MOBI, FB2,
//! DOCX, …) are first extracted, streaming, to a plain text file in the cache folder.

mod book_error;
mod book_format;
mod book_info;
mod book_source;
mod chm;
mod detect;
mod djvu;
mod epub;
mod extract;
mod html;
pub mod image;
mod markdown;
mod mobi;
mod open_book;
mod open_books;
mod open_ctx;
mod open_source;
mod pdf;
mod rtf;
mod section;
mod section_meta;
pub mod text;
mod txt;
mod window;
mod xmldoc;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use book_error::BookError;
pub use book_format::BookFormat;
pub use book_info::BookInfo;
pub use book_source::BookSource;
pub use detect::detect;
pub use open_book::{OpenBook, KEEP_AHEAD, KEEP_BEHIND};
pub use open_books::{OpenBooks, Reopen};
pub use open_ctx::OpenCtx;
pub use open_source::open_source;
pub use section::Section;
pub use section_meta::SectionMeta;
