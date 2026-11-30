//! Code used by two or more modules.

mod app_error;
pub mod block;
mod cosine_distance;
mod detect_lang;
mod embed;
mod finder;
mod fold;
mod head;
mod image_paragraph;
mod lang_name;
mod library_file;
mod loose_id;
mod now_iso;
mod now_ms;
mod parse_object;
mod replace_words;
pub mod sentences;
mod unique_slug;
mod word_count;

pub use app_error::AppError;
pub use cosine_distance::cosine_distance;
pub use detect_lang::detect_lang;
pub use embed::{embed, DIMS};
pub use finder::Finder;
pub use fold::fold;
pub use head::head;
pub use image_paragraph::{image_key, image_paragraph, IMAGE_MARK};
pub use lang_name::lang_name;
pub use library_file::library_file;
pub use loose_id::loose_id;
pub use now_iso::now_iso;
pub use now_ms::now_ms;
pub use parse_object::parse_object;
pub use replace_words::replace_words;
pub use unique_slug::unique_slug;
pub use word_count::word_count;
