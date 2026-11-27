//! What the loop reports to the UI while a turn runs.

use super::message::{AgentNotice, ToolCallId};
use crate::agent::tools::output::ToolOutput;
use crate::db::result::QueryOutput;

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
    /// Rows the final answer's `a2ui` modules will show, read while
    /// checking them (by bound SQL), so the app needn't run them again.
    /// Sent just before that answer's `AssistantText`.
    ModuleRows(Vec<(String, QueryOutput)>),
    TurnFinished,
    /// The turn ended early; also recorded in history.
    Failed(AgentNotice),
}
