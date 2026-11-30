//! BenNovel core: use cases (services), their ports and the `ai_kit` engine.
//! Knows nothing about Tauri, HTTP or SQL, so any app (Tauri, server) can reuse it.

pub mod ai_kit;
pub mod modules;
pub mod shared;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
