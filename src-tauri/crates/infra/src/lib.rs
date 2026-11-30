//! BenNovel outbound adapters: SeaORM entities and the repositories that implement
//! the core's ports. No Tauri: any app (Tauri, server) can reuse it.

mod begin_write;
mod db_connect;
mod db_err;
pub mod entities;
pub mod modules;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use begin_write::begin_write;
pub use db_connect::{connect, BUSY_TIMEOUT};
pub use db_err::db_err;
pub use sea_orm::DatabaseConnection;
