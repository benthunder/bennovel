//! App-side helpers shared by the Tauri adapters.

mod block_on;
mod block_on_library;
mod migrate_library_file;
mod run_ai;
mod sqlite_file;
mod user_db;
mod user_llm;
mod with_library;

pub use block_on::block_on;
pub use block_on_library::block_on_library;
pub use migrate_library_file::{migrate_copy, migrate_library_file, migrate_schema};
pub use run_ai::run_ai;
pub use sqlite_file::open_sqlite;
pub use user_db::{open_library, user_db, user_db_path};
pub use user_llm::user_llm;
pub use with_library::{sqlite_err, with_library};
