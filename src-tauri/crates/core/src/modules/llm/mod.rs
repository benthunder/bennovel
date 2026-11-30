//! The user's own LLM: any chat API in the OpenAI format, set per library.

mod base_url;
mod dto;
mod ports;
mod service;

pub use base_url::{is_local, normalize_base};
pub use dto::{LlmConfig, LlmSettings};
pub use ports::{LlmClient, LlmConfigRepo};
pub use service::LlmService;
