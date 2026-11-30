//! App-side helpers shared by the Tauri adapters.

mod user_db;

pub use user_db::{open_library, user_db, user_db_path};
