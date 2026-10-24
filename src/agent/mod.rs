//! Agent-side building blocks: slash-command parsing, the provider/model
//! catalog, the agent runtime built on rig, and the transcript the agent
//! panel renders.

pub mod commands;
pub mod core;
pub mod history;
pub mod message;
pub mod models;
pub mod openai;
pub mod opencode;
pub mod providers;
pub mod selection;
pub mod tools;
pub mod touched;
pub mod transcript;
