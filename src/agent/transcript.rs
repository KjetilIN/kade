//! What the agent panel renders: the conversation as a flat list of items,
//! with each tool call and its result folded into one item. Built from
//! history after a turn, and updated from `AgentEvent`s while one runs.
//! `blocks` then groups each turn's tool calls into one collapsible run.

use crate::agent::core::AgentEvent;
use crate::agent::message::{
    AgentNotice, KadeAgentMessage, NoticeTier, SelectionContext, ToolCallId,
};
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
    const fn is_tool(&self) -> bool {
        matches!(self, Self::Tool { .. })
    }

    const fn failed(&self) -> bool {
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
        AgentEvent::TurnFinished => {}
    }
}

/// Adds a chunk of reply text to the reply being written, or starts one.
/// For streamed replies, which the loop doesn't produce yet.
#[allow(dead_code)]
pub fn append_assistant_text(items: &mut Vec<ChatItem>, chunk: &str) {
    if let Some(ChatItem::Assistant(text)) = items.last_mut() {
        text.push_str(chunk);
    } else {
        items.push(ChatItem::Assistant(chunk.to_string()));
    }
}

/// The SQL a `select_query` call ran, for showing it in the panel.
pub fn sql_of(args: &serde_json::Value) -> Option<&str> {
    args.get("sql").and_then(serde_json::Value::as_str)
}

/// One piece of the rendered conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    User(String),
    Context(SelectionContext),
    Assistant(String),
    /// A turn's tool calls, and any text between them, shown as one
    /// collapsible group above the answer.
    Run(Run),
    Notice(AgentNotice),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// The first call's id: stable across rebuilds from history, so the
    /// panel can remember which runs the user opened.
    pub key: String,
    pub items: Vec<ChatItem>,
    pub steps: usize,
    /// Failed calls that a later call to the same tool made up for.
    pub recovered: usize,
    /// Whether this run belongs to the latest turn.
    pub latest: bool,
}

/// Groups the items into blocks: per turn (each starting at a user
/// message), the tool calls go into one `Run`; the final answer and any
/// notices follow it.
pub fn blocks(items: &[ChatItem]) -> Vec<Block> {
    let starts: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| matches!(item, ChatItem::User(_)).then_some(index))
        .collect();
    let mut bounds = Vec::new();
    if starts.first() != Some(&0) && !items.is_empty() {
        bounds.push(0);
    }
    bounds.extend(starts);
    let last_turn = bounds.len().saturating_sub(1);

    let mut blocks = Vec::new();
    for (turn, &start) in bounds.iter().enumerate() {
        let end = bounds.get(turn + 1).copied().unwrap_or(items.len());
        turn_blocks(&items[start..end], turn == last_turn, &mut blocks);
    }
    blocks
}

fn turn_blocks(turn: &[ChatItem], latest: bool, blocks: &mut Vec<Block>) {
    let (user, rest) = match turn.split_first() {
        Some((ChatItem::User(text), rest)) => (Some(text), rest),
        _ => (None, turn),
    };
    if let Some(text) = user {
        blocks.push(Block::User(text.clone()));
    }
    let rest = match rest.split_first() {
        Some((ChatItem::Context(context), rest)) => {
            blocks.push(Block::Context(context.clone()));
            rest
        }
        _ => rest,
    };

    let notices_from = rest
        .iter()
        .rposition(|item| !matches!(item, ChatItem::Notice(_)))
        .map_or(0, |index| index + 1);
    let (body, notices) = rest.split_at(notices_from);

    if body.iter().any(ChatItem::is_tool) {
        let (run, answer) = match body.split_last() {
            Some((ChatItem::Assistant(text), run)) => (run, Some(text)),
            _ => (body, None),
        };
        blocks.push(Block::Run(make_run(run, latest)));
        if let Some(text) = answer {
            blocks.push(Block::Assistant(text.clone()));
        }
    } else {
        blocks.extend(body.iter().filter_map(|item| match item {
            ChatItem::Assistant(text) => Some(Block::Assistant(text.clone())),
            _ => None,
        }));
    }

    blocks.extend(notices.iter().filter_map(|item| match item {
        ChatItem::Notice(notice) => Some(Block::Notice(notice.clone())),
        _ => None,
    }));
}

fn make_run(items: &[ChatItem], latest: bool) -> Run {
    let key = items
        .iter()
        .find_map(|item| match item {
            ChatItem::Tool { call_id, .. } => Some(call_id.0.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let steps = items.iter().filter(|item| item.is_tool()).count();
    let recovered = items
        .iter()
        .enumerate()
        .filter(|(index, item)| {
            let ChatItem::Tool { name, .. } = item else {
                return false;
            };
            item.failed()
                && items[index + 1..].iter().any(|later| {
                    matches!(later, ChatItem::Tool { name: later_name, status: ToolStatus::Done(output), .. }
                        if later_name == name && !output.is_error)
                })
        })
        .count();
    Run {
        key,
        items: items.to_vec(),
        steps,
        recovered,
        latest,
    }
}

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
            KadeAgentMessage::User {
                text: "hi".into(),
                context: None,
            },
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
                notice: AgentNotice::soft("Cancelled."),
            },
        ]);

        assert!(
            matches!(&items[0], ChatItem::Tool { status: ToolStatus::Done(output), .. }
            if output.is_error)
        );
        assert_eq!(items[1], ChatItem::Notice(AgentNotice::soft("Cancelled.")));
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
                context: None,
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
        apply_event(&mut items, AgentEvent::Failed(AgentNotice::alert("boom")));
        assert_eq!(items, vec![ChatItem::Notice(AgentNotice::alert("boom"))]);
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

    fn tool(call_id: &str, name: &str, status: ToolStatus) -> ChatItem {
        ChatItem::Tool {
            call_id: id(call_id),
            name: name.into(),
            args: json!({}),
            status,
        }
    }

    fn done(content: &str) -> ToolStatus {
        ToolStatus::Done(ToolOutput::ok(content, false))
    }

    fn failed() -> ToolStatus {
        ToolStatus::Done(ToolOutput::error("bad"))
    }

    #[test]
    fn paused_calls_can_be_marked_as_waiting() {
        let mut items = from_history(&[call("a")]);
        mark_awaiting_approval(&mut items, &id("a"));
        assert!(matches!(
            &items[0],
            ChatItem::Tool {
                status: ToolStatus::AwaitingApproval,
                ..
            }
        ));
    }

    #[test]
    fn streamed_chunks_extend_the_reply_being_written() {
        let mut items = vec![ChatItem::User("hi".into())];
        append_assistant_text(&mut items, "Hel");
        append_assistant_text(&mut items, "lo");
        assert_eq!(items[1], ChatItem::Assistant("Hello".into()));

        items.push(tool("a", "read_schema", done("x")));
        append_assistant_text(&mut items, "Next");
        assert_eq!(items.len(), 4);
    }

    #[test]
    fn a_turns_tool_calls_become_one_run_above_the_answer() {
        let items = vec![
            ChatItem::User("q".into()),
            ChatItem::Assistant("Let me look.".into()),
            tool("a", "read_schema", done("public.users")),
            tool("b", "select_query", failed()),
            tool("c", "select_query", done("1")),
            ChatItem::Assistant("The answer.".into()),
        ];

        let blocks = blocks(&items);

        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0], Block::User("q".into()));
        let Block::Run(run) = &blocks[1] else {
            panic!("expected a run, got {:?}", blocks[1]);
        };
        assert_eq!(run.key, "a");
        assert_eq!(run.steps, 3);
        assert_eq!(run.recovered, 1);
        assert_eq!(run.items.len(), 4);
        assert!(run.latest);
        assert_eq!(blocks[2], Block::Assistant("The answer.".into()));
    }

    #[test]
    fn a_failure_with_no_later_success_is_not_recovered() {
        let items = vec![
            ChatItem::User("q".into()),
            tool("a", "select_query", failed()),
            tool("b", "read_schema", done("x")),
            ChatItem::Assistant("Sorry.".into()),
        ];
        let Block::Run(run) = &blocks(&items)[1] else {
            panic!("expected a run");
        };
        assert_eq!(run.recovered, 0);
    }

    #[test]
    fn a_turn_without_tools_has_no_run() {
        let items = vec![
            ChatItem::User("hi".into()),
            ChatItem::Assistant("Hello.".into()),
        ];
        assert_eq!(
            blocks(&items),
            vec![Block::User("hi".into()), Block::Assistant("Hello.".into())]
        );
    }

    #[test]
    fn notices_come_after_the_run_and_only_the_last_turn_is_latest() {
        let items = vec![
            ChatItem::User("one".into()),
            tool("a", "read_schema", done("x")),
            ChatItem::Assistant("First.".into()),
            ChatItem::User("two".into()),
            tool("b", "select_query", ToolStatus::Running),
            ChatItem::Notice(AgentNotice::soft("Cancelled.")),
        ];

        let blocks = blocks(&items);

        assert!(matches!(&blocks[1], Block::Run(run) if !run.latest));
        assert!(matches!(&blocks[4], Block::Run(run) if run.latest && run.key == "b"));
        assert_eq!(
            blocks.last(),
            Some(&Block::Notice(AgentNotice::soft("Cancelled.")))
        );
    }

    #[test]
    fn a_notice_without_a_user_message_still_shows() {
        let items = vec![ChatItem::Notice(AgentNotice::alert("Project gone."))];
        assert_eq!(
            blocks(&items),
            vec![Block::Notice(AgentNotice::alert("Project gone."))]
        );
    }

    #[test]
    fn the_run_key_survives_a_rebuild_from_history() {
        let messages = [
            KadeAgentMessage::User {
                text: "q".into(),
                context: None,
            },
            call("a"),
            result("a", ToolOutput::ok("1", false)),
            KadeAgentMessage::AssistantText {
                text: "Done.".into(),
            },
        ];
        let first = blocks(&from_history(&messages));
        let second = blocks(&from_history(&messages));
        assert!(matches!(&first[1], Block::Run(run) if run.key == "a"));
        assert_eq!(first, second);
    }

    #[test]
    fn turn_state_follows_the_latest_turn() {
        let mut items = vec![ChatItem::User("q".into())];
        assert_eq!(
            turn_state(&items, true),
            TurnState::Running {
                action: "Thinking…".into()
            }
        );

        items.push(tool("a", "select_query", ToolStatus::Running));
        assert_eq!(
            turn_state(&items, true),
            TurnState::Running {
                action: "Running select_query…".into()
            }
        );

        items.push(ChatItem::Notice(AgentNotice::alert("Overloaded.")));
        assert_eq!(turn_state(&items, false), TurnState::Failed);

        // A new turn starts clean, and soft notices aren't failures.
        items.push(ChatItem::User("again".into()));
        items.push(ChatItem::Notice(AgentNotice::soft("Cancelled.")));
        assert_eq!(turn_state(&items, false), TurnState::Idle);

        items.push(tool("b", "select_query", ToolStatus::AwaitingApproval));
        assert_eq!(turn_state(&items, false), TurnState::AwaitingApproval);
    }

    #[test]
    fn the_pending_step_shows_while_the_model_is_working() {
        let mut items = vec![ChatItem::User("q".into())];
        assert_eq!(pending_step(&items, false), None);
        assert_eq!(pending_step(&items, true), Some("Thinking…"));

        items.push(tool("a", "read_schema", ToolStatus::Running));
        assert_eq!(pending_step(&items, true), None);

        items[1] = tool("a", "read_schema", done("x"));
        assert_eq!(
            pending_step(&items, true),
            Some("Thinking about the results…")
        );

        items.push(tool("b", "select_query", ToolStatus::AwaitingApproval));
        assert_eq!(pending_step(&items, true), None);

        // A new turn starts over.
        items.push(ChatItem::User("again".into()));
        assert_eq!(pending_step(&items, true), Some("Thinking…"));
    }

    #[test]
    fn diagram_context_shows_after_its_message_and_outside_the_run() {
        let context = SelectionContext {
            tables: vec!["public.orders".into()],
            text: "slice".into(),
        };
        let items = from_history(&[
            KadeAgentMessage::User {
                text: "q".into(),
                context: Some(context.clone()),
            },
            call("a"),
            result("a", ToolOutput::ok("1", false)),
            KadeAgentMessage::AssistantText {
                text: "answer".into(),
            },
        ]);
        assert_eq!(items[1], ChatItem::Context(context.clone()));
        let blocks = blocks(&items);
        assert_eq!(blocks[0], Block::User("q".into()));
        assert_eq!(blocks[1], Block::Context(context));
        let Block::Run(run) = &blocks[2] else {
            panic!("expected the run third, got {blocks:?}");
        };
        assert!(run
            .items
            .iter()
            .all(|item| !matches!(item, ChatItem::Context(_))));
        assert_eq!(blocks[3], Block::Assistant("answer".into()));
    }
}
