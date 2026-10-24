//! What the loop reports to the UI while a turn runs.

use super::message::{AgentNotice, ToolCallId};
use crate::agent::tools::output::ToolOutput;

#[derive(Debug, Clone)]
pub enum AgentEvent {
    /// The model's full text for one step (not streamed yet).
    AssistantText(String),
    ToolCallStarted {
        call_id: ToolCallId,
        name: String,
        args: serde_json::Value,
    },
    ToolCallFinished {
        call_id: ToolCallId,
        output: ToolOutput,
    },
    /// The turn is paused until `resolve_approval` is called for this call.
    ApprovalRequired {
        call_id: ToolCallId,
        name: String,
        args: serde_json::Value,
    },
    TurnFinished,
    /// The turn ended early; also recorded in history.
    Failed(AgentNotice),
}
