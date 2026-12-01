//! BenNovel outbound adapters: SeaORM entities and the repositories that implement
//! the core's ports. No Tauri: any app (Tauri, server) can reuse it.

mod begin_write;
mod chapter_order;
mod db_connect;
mod db_err;
pub mod entities;
pub mod modules;
mod new_uid;
mod segment_blocks;
mod state_value;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use begin_write::begin_write;
pub use chapter_order::{chapter_at, chapter_ids};
pub use db_connect::{connect, connect_single, BUSY_TIMEOUT};
pub use db_err::db_err;
pub use new_uid::new_uid;
pub use sea_orm::DatabaseConnection;
pub use segment_blocks::{placed_blocks, put_blocks, version_paragraphs, write_blocks};
pub use state_value::{get_state, set_state};
