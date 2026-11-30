//! App-side helpers shared by the Tauri adapters.

mod user_db;
mod with_library;

pub use user_db::{open_library, user_db, user_db_path};
pub use with_library::{sqlite_err, with_library};
