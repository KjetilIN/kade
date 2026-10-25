//! Where the conversation is: idle, running, waiting for approval, or
//! failed.

use super::{ChatItem, ToolStatus};
use crate::agent::message::NoticeTier;

/// Where the conversation is, for the composer, the tab marker and the
/// approval bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnState {
    Idle,
    /// `action` is what the status line shows.
    Running {
        action: String,
    },
    AwaitingApproval,
    /// The latest turn ended with an alert.
    Failed,
}

/// The items from the latest user message on.
fn latest_turn(items: &[ChatItem]) -> &[ChatItem] {
    items
        .iter()
        .rposition(|item| matches!(item, ChatItem::User(_)))
        .map_or(items, |start| &items[start..])
}

pub fn turn_state(items: &[ChatItem], running: bool) -> TurnState {
    let latest_turn = latest_turn(items);

    if !running
        && latest_turn.iter().any(|item| {
            matches!(
                item,
                ChatItem::Tool {
                    status: ToolStatus::AwaitingApproval,
                    ..
                }
            )
        })
    {
        return TurnState::AwaitingApproval;
    }
    if running {
        let action = latest_turn
            .iter()
            .rev()
            .find_map(|item| match item {
                ChatItem::Tool {
                    name,
                    status: ToolStatus::Running,
                    ..
                } => Some(format!("Running {name}…")),
                _ => None,
            })
            .unwrap_or_else(|| "Thinking…".to_string());
        return TurnState::Running { action };
    }
    let failed = latest_turn
        .iter()
        .any(|item| matches!(item, ChatItem::Notice(notice) if notice.tier == NoticeTier::Alert));
    if failed {
        TurnState::Failed
    } else {
        TurnState::Idle
    }
}

/// The step shown at the bottom of the transcript while the agent waits on
/// the model. `None` when a tool row already shows what's happening.
pub fn pending_step(items: &[ChatItem], running: bool) -> Option<&'static str> {
    if !running {
        return None;
    }
    let latest_turn = latest_turn(items);
    let busy = latest_turn.iter().any(|item| {
        matches!(
            item,
            ChatItem::Tool {
                status: ToolStatus::Running | ToolStatus::AwaitingApproval,
                ..
            }
        )
    });
    if busy {
        None
    } else if latest_turn.iter().any(ChatItem::is_tool) {
        Some("Thinking about the results…")
    } else {
        Some("Thinking…")
    }
}
