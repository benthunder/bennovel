//! Shared AI engine: a feature flow only configures prompts, tools and steps.

// why: the engine lands before its first flow; remove once a module uses it.
#![allow(dead_code, unused_imports)]

mod agent;
mod ai_error;
mod chat;
mod flow;
mod flow_ctx;
mod prompt;
mod step;
mod step_outcome;
mod step_trace;
pub mod steps;
#[cfg(test)]
pub mod testing;
mod tool;

pub use agent::Agent;
pub use ai_error::AiError;
pub use chat::Chat;
pub use flow::Flow;
pub use flow_ctx::FlowCtx;
pub use prompt::Prompt;
pub use step::Step;
pub use step_outcome::StepOutcome;
pub use step_trace::StepTrace;
pub use tool::Tool;
