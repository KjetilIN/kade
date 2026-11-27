//! The transcript grouped for display: per turn, the user's message, one
//! collapsible run of tool calls, then the answer and any notices.

use super::{ChatItem, ToolStatus};
use crate::agent::message::{AgentNotice, SelectionContext, ToolCallId};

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

/// The index of the conversation's latest answer, when the conversation
/// ends with one (notices aside): its quick replies are the ones still
/// answerable.
pub fn latest_answer(blocks: &[Block]) -> Option<usize> {
    let index = blocks
        .iter()
        .rposition(|block| !matches!(block, Block::Notice(_)))?;
    matches!(blocks[index], Block::Assistant(_)).then_some(index)
}

/// The key of the run holding `call_id`'s row, if any.
pub fn run_key_of(blocks: Vec<Block>, call_id: &ToolCallId) -> Option<String> {
    blocks.into_iter().find_map(|block| match block {
        Block::Run(run)
            if run.items.iter().any(
                |item| matches!(item, ChatItem::Tool { call_id: id, .. } if id == call_id),
            ) =>
        {
            Some(run.key)
        }
        _ => None,
    })
}
