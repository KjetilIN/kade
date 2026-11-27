//! What the agent panel renders: the conversation as a flat list of items,
//! with each tool call and its result folded into one item. Built from
//! history after a turn, and updated from `AgentEvent`s while one runs.
//! `blocks` then groups each turn's tool calls into one collapsible run,
//! and `status` says where the conversation is.

mod blocks;
mod status;
#[cfg(test)]
mod tests;

pub use blocks::{blocks, latest_answer, run_key_of, Block, Run};
pub use status::{pending_step, turn_state, TurnState};

use crate::agent::a2ui::{self, Segment, UiSpec};
use crate::agent::message::{AgentNotice, KadeAgentMessage, SelectionContext, ToolCallId};
use crate::agent::tools::output::{ToolOutput, UiAction};
use crate::agent::tools::tool_types::ToolType;
use crate::agent::AgentEvent;
use crate::db::schema::SchemaSnapshot;
use crate::sql::classify::{classify_sql, StatementKind};
use crate::sql::statements::split_statements;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    AwaitingApproval,
    Done(ToolOutput),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatItem {
    User(String),
    /// Diagram tables attached to the user message right before it.
    Context(SelectionContext),
    Assistant(String),
    Tool {
        call_id: ToolCallId,
        name: String,
        args: serde_json::Value,
        status: ToolStatus,
    },
    Notice(AgentNotice),
}

impl ChatItem {
    pub const fn is_tool(&self) -> bool {
        matches!(self, Self::Tool { .. })
    }

    pub const fn failed(&self) -> bool {
        matches!(self, Self::Tool { status: ToolStatus::Done(output), .. } if output.is_error)
    }
}

/// The transcript for a finished (or paused) turn. A call without a result
/// yet shows as running — `mark_awaiting_approval` marks the paused ones.
pub fn from_history(messages: &[KadeAgentMessage]) -> Vec<ChatItem> {
    let mut items = Vec::new();
    for message in messages {
        match message {
            KadeAgentMessage::User { text, context } => {
                items.push(ChatItem::User(text.clone()));
                items.extend(context.clone().map(ChatItem::Context));
            }
            KadeAgentMessage::AssistantText { text } => {
                items.push(ChatItem::Assistant(text.clone()));
            }
            KadeAgentMessage::ToolCall { id, name, args } => items.push(ChatItem::Tool {
                call_id: id.clone(),
                name: name.clone(),
                args: args.clone(),
                status: ToolStatus::Running,
            }),
            KadeAgentMessage::ToolResult {
                call_id, output, ..
            } => set_status(&mut items, call_id, ToolStatus::Done(output.clone())),
            KadeAgentMessage::Error { notice } => items.push(ChatItem::Notice(notice.clone())),
            // The answer it's about was never shown: drop it too.
            KadeAgentMessage::UiFeedback { .. } => {
                if matches!(items.last(), Some(ChatItem::Assistant(_))) {
                    items.pop();
                }
            }
        }
    }
    items
}

/// Marks a call as waiting for the user's approval.
pub fn mark_awaiting_approval(items: &mut [ChatItem], call_id: &ToolCallId) {
    set_status(items, call_id, ToolStatus::AwaitingApproval);
}

/// Updates `items` for one event from a running turn.
pub fn apply_event(items: &mut Vec<ChatItem>, event: AgentEvent) {
    match event {
        AgentEvent::AssistantText(text) => items.push(ChatItem::Assistant(text)),
        AgentEvent::ToolCallStarted {
            call_id,
            name,
            args,
        } => upsert_tool(items, call_id, name, args, ToolStatus::Running),
        AgentEvent::ToolCallFinished { call_id, output } => {
            set_status(items, &call_id, ToolStatus::Done(output));
        }
        AgentEvent::ApprovalRequired {
            call_id,
            name,
            args,
        } => upsert_tool(items, call_id, name, args, ToolStatus::AwaitingApproval),
        AgentEvent::Failed(notice) => items.push(ChatItem::Notice(notice)),
        // For the modules' data, not the transcript.
        AgentEvent::ModuleRows(_) | AgentEvent::TurnFinished => {}
    }
}

/// The SQL a `select_query` call ran, for showing it in the panel.
pub fn sql_of(args: &serde_json::Value) -> Option<&str> {
    args.get("sql").and_then(serde_json::Value::as_str)
}

/// The rows an `execute_statement` call says it would change: its
/// `preview_sql`, when that's one read-only statement.
pub fn preview_sql_of(args: &serde_json::Value) -> Option<String> {
    let sql = args.get("preview_sql")?.as_str()?.trim();
    match split_statements(sql).as_slice() {
        [statement] if classify_sql(statement) == StatementKind::ReadOnly => Some(sql.to_string()),
        _ => None,
    }
}

/// The previews of the statements among `items` still waiting for the
/// user's approval, by call.
pub fn previews_in(items: &[ChatItem]) -> Vec<(ToolCallId, String)> {
    items
        .iter()
        .filter_map(|item| match item {
            ChatItem::Tool {
                call_id,
                name,
                args,
                status: ToolStatus::AwaitingApproval,
            } if name == ToolType::ExecuteStatement.name() => {
                preview_sql_of(args).map(|sql| (call_id.clone(), sql))
            }
            _ => None,
        })
        .collect()
}

/// Where a `propose_note` call would pin its note, and the note.
pub fn proposed_note(args: &serde_json::Value) -> Option<(String, String)> {
    let table = args.get("table")?.as_str()?;
    let text = args.get("text")?.as_str()?;
    let target = match args.get("column").and_then(serde_json::Value::as_str) {
        Some(column) if !column.trim().is_empty() => format!("{table}.{column}"),
        _ => table.to_string(),
    };
    Some((target, text.to_string()))
}

/// The working `a2ui` modules in the answers among `items`, with each
/// block's source (which identifies it), in order.
pub fn modules_in(items: &[ChatItem]) -> Vec<(String, UiSpec)> {
    items
        .iter()
        .filter_map(|item| match item {
            ChatItem::Assistant(text) => Some(a2ui::split(text)),
            _ => None,
        })
        .flatten()
        .filter_map(|segment| match segment {
            Segment::Module {
                source,
                spec: Ok(spec),
            } => Some((source, spec)),
            _ => None,
        })
        .collect()
}

/// The diagrams `show_in_diagram` drew among `items` (#214), in order.
pub fn diagrams_in(items: &[ChatItem]) -> Vec<(ToolCallId, SchemaSnapshot, String)> {
    items
        .iter()
        .filter_map(|item| match item {
            ChatItem::Tool {
                call_id,
                status: ToolStatus::Done(output),
                ..
            } => match &output.ui {
                Some(UiAction::ShowTables { tables, caption }) => {
                    Some((call_id.clone(), tables.clone(), caption.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn set_status(items: &mut [ChatItem], id: &ToolCallId, new_status: ToolStatus) {
    let item = items.iter_mut().rev().find_map(|item| match item {
        ChatItem::Tool {
            call_id, status, ..
        } if call_id == id => Some(status),
        _ => None,
    });
    if let Some(status) = item {
        *status = new_status;
    }
}

fn upsert_tool(
    items: &mut Vec<ChatItem>,
    call_id: ToolCallId,
    name: String,
    args: serde_json::Value,
    status: ToolStatus,
) {
    let exists = items
        .iter()
        .any(|item| matches!(item, ChatItem::Tool { call_id: id, .. } if *id == call_id));
    if exists {
        set_status(items, &call_id, status);
    } else {
        items.push(ChatItem::Tool {
            call_id,
            name,
            args,
            status,
        });
    }
}
