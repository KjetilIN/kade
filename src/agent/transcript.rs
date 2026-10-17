//! What the agent panel renders: the conversation as a flat list of items,
//! with each tool call and its result folded into one item. Built from
//! history after a turn, and updated from `AgentEvent`s while one runs.

use crate::agent::core::AgentEvent;
use crate::agent::message::{KadeAgentMessage, ToolCallId};
use crate::agent::tools::output::ToolOutput;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    AwaitingApproval,
    Done(ToolOutput),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatItem {
    User(String),
    Assistant(String),
    Tool {
        call_id: ToolCallId,
        name: String,
        args: serde_json::Value,
        status: ToolStatus,
    },
    Error(String),
}

/// The transcript for a finished (or paused) turn. A call without a result
/// yet shows as running — `apply_event` marks it awaiting approval live.
pub fn from_history(messages: &[KadeAgentMessage]) -> Vec<ChatItem> {
    let mut items = Vec::new();
    for message in messages {
        match message {
            KadeAgentMessage::User { text } => items.push(ChatItem::User(text.clone())),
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
            KadeAgentMessage::Error { message } => items.push(ChatItem::Error(message.clone())),
        }
    }
    items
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
        AgentEvent::Failed(message) => items.push(ChatItem::Error(message)),
        AgentEvent::TurnFinished => {}
    }
}

/// The SQL a `select_query` call ran, for showing it in the panel.
pub fn sql_of(args: &serde_json::Value) -> Option<&str> {
    args.get("sql").and_then(serde_json::Value::as_str)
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn id(value: &str) -> ToolCallId {
        ToolCallId(value.into())
    }

    fn call(call_id: &str) -> KadeAgentMessage {
        KadeAgentMessage::ToolCall {
            id: id(call_id),
            name: "select_query".into(),
            args: json!({ "sql": "SELECT 1" }),
        }
    }

    fn result(call_id: &str, output: ToolOutput) -> KadeAgentMessage {
        KadeAgentMessage::ToolResult {
            call_id: id(call_id),
            name: "select_query".into(),
            output,
        }
    }

    #[test]
    fn history_becomes_one_item_per_message_with_results_folded_in() {
        let items = from_history(&[
            KadeAgentMessage::User { text: "hi".into() },
            KadeAgentMessage::AssistantText {
                text: "Checking.".into(),
            },
            call("a"),
            result("a", ToolOutput::ok("?column?\n1", false)),
            KadeAgentMessage::AssistantText {
                text: "It's 1.".into(),
            },
        ]);

        assert_eq!(items.len(), 4);
        assert_eq!(items[0], ChatItem::User("hi".into()));
        assert!(
            matches!(&items[2], ChatItem::Tool { status: ToolStatus::Done(output), .. }
            if output.content == "?column?\n1")
        );
        assert_eq!(items[3], ChatItem::Assistant("It's 1.".into()));
    }

    #[test]
    fn a_call_without_a_result_shows_as_running() {
        let items = from_history(&[call("a")]);
        assert!(matches!(
            &items[0],
            ChatItem::Tool {
                status: ToolStatus::Running,
                ..
            }
        ));
    }

    #[test]
    fn tool_errors_and_agent_errors_are_kept() {
        let items = from_history(&[
            call("a"),
            result("a", ToolOutput::error("syntax error")),
            KadeAgentMessage::Error {
                message: "cancelled".into(),
            },
        ]);

        assert!(
            matches!(&items[0], ChatItem::Tool { status: ToolStatus::Done(output), .. }
            if output.is_error)
        );
        assert_eq!(items[1], ChatItem::Error("cancelled".into()));
    }

    #[test]
    fn a_result_is_matched_to_its_own_call() {
        let items = from_history(&[
            call("a"),
            call("b"),
            result("b", ToolOutput::ok("b's result", false)),
        ]);

        assert!(matches!(
            &items[0],
            ChatItem::Tool {
                status: ToolStatus::Running,
                ..
            }
        ));
        assert!(
            matches!(&items[1], ChatItem::Tool { status: ToolStatus::Done(output), .. }
            if output.content == "b's result")
        );
    }

    #[test]
    fn events_build_the_same_items_as_history() {
        let output = ToolOutput::ok("public.users", false);
        let mut live = vec![ChatItem::User("tables?".into())];
        for event in [
            AgentEvent::AssistantText("Looking.".into()),
            AgentEvent::ToolCallStarted {
                call_id: id("a"),
                name: "select_query".into(),
                args: json!({ "sql": "SELECT 1" }),
            },
            AgentEvent::ToolCallFinished {
                call_id: id("a"),
                output: output.clone(),
            },
            AgentEvent::AssistantText("One table.".into()),
            AgentEvent::TurnFinished,
        ] {
            apply_event(&mut live, event);
        }

        let from_history = from_history(&[
            KadeAgentMessage::User {
                text: "tables?".into(),
            },
            KadeAgentMessage::AssistantText {
                text: "Looking.".into(),
            },
            call("a"),
            result("a", output),
            KadeAgentMessage::AssistantText {
                text: "One table.".into(),
            },
        ]);
        assert_eq!(live, from_history);
    }

    #[test]
    fn approval_marks_the_call_as_waiting() {
        let mut items = Vec::new();
        apply_event(
            &mut items,
            AgentEvent::ApprovalRequired {
                call_id: id("a"),
                name: "select_query".into(),
                args: json!({}),
            },
        );
        assert!(matches!(
            &items[0],
            ChatItem::Tool {
                status: ToolStatus::AwaitingApproval,
                ..
            }
        ));

        // Approving runs it: the same item goes back to running.
        apply_event(
            &mut items,
            AgentEvent::ToolCallStarted {
                call_id: id("a"),
                name: "select_query".into(),
                args: json!({}),
            },
        );
        assert_eq!(items.len(), 1);
        assert!(matches!(
            &items[0],
            ChatItem::Tool {
                status: ToolStatus::Running,
                ..
            }
        ));
    }

    #[test]
    fn a_failure_is_appended_as_an_error() {
        let mut items = Vec::new();
        apply_event(&mut items, AgentEvent::Failed("boom".into()));
        assert_eq!(items, vec![ChatItem::Error("boom".into())]);
    }

    #[test]
    fn a_result_for_an_unknown_call_is_ignored() {
        let mut items = vec![ChatItem::User("hi".into())];
        apply_event(
            &mut items,
            AgentEvent::ToolCallFinished {
                call_id: id("missing"),
                output: ToolOutput::ok("x", false),
            },
        );
        assert_eq!(items, vec![ChatItem::User("hi".into())]);
    }

    #[test]
    fn sql_is_read_from_the_arguments() {
        assert_eq!(sql_of(&json!({ "sql": "SELECT 1" })), Some("SELECT 1"));
        assert_eq!(sql_of(&json!({ "table": "users" })), None);
        assert_eq!(sql_of(&json!({ "sql": 1 })), None);
    }
}
