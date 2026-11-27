//! Agent-side building blocks: the providers and their models, the agent
//! loop built on rig, its tools, slash-command parsing, and the transcript
//! the agent panel renders.

pub mod a2ui;
pub mod commands;
pub mod models;
pub mod provider;
mod runtime;
pub mod selection;
pub mod tools;
pub mod touched;
pub mod transcript;

pub use models::ModelSelection;
pub use provider::{validate_api_key, ApiKeySource, KadeAgentProvider, ProviderKeySources};
pub use runtime::{message, missing_key_message, AgentConfig, AgentError, AgentEvent, KadeAgent};
