//! Conversation history: the full record the UI renders, plus a trimmed
//! view of it sent to the model.

use std::collections::HashSet;

use rig::message::{
    AssistantContent, CallId, Message, ToolName, ToolResult, ToolResultContent, UserContent,
};

use crate::agent::message::{KadeAgentMessage, MessageId, ToolCallId};

#[derive(Debug, Default)]
pub struct KadeAgentHistoryManager {
    messages: Vec<KadeAgentMessage>,
    next_id: u64,
    /// Rough budget for the model-facing history; older turns are dropped in
    /// `to_request_history`, never from `messages`.
    max_context_chars: usize,
}

impl KadeAgentHistoryManager {
    pub const fn new(max_context_chars: usize) -> Self {
        Self {
            messages: Vec::new(),
            next_id: 0,
            max_context_chars,
        }
    }

    pub fn push(&mut self, message: KadeAgentMessage) -> MessageId {
        self.messages.push(message);
        self.next_id += 1;
        MessageId(self.next_id - 1)
    }

    /// The full, untruncated history — what the UI renders.
    pub fn messages(&self) -> &[KadeAgentMessage] {
        &self.messages
    }

    /// The model-visible history, trimmed to `max_context_chars`. Kade's
    /// messages are grouped into provider turns: consecutive assistant text
    /// and tool calls form one assistant message, and tool results plus the
    /// next user text form one user message (Anthropic requires every tool
    /// call's result in the user turn right after it).
    pub fn to_request_history(&self) -> Vec<Message> {
        let mut turns = Vec::new();
        let mut assistant: Vec<AssistantContent> = Vec::new();
        let mut user: Vec<UserContent> = Vec::new();

        for message in &self.messages[self.context_start()..] {
            match message {
                KadeAgentMessage::User { text, context } => {
                    flush(&mut turns, &mut assistant);
                    user.push(UserContent::text(text));
                    if let Some(context) = context {
                        user.push(UserContent::text(&context.text));
                    }
                }
                KadeAgentMessage::AssistantText { text } => {
                    flush(&mut turns, &mut user);
                    assistant.push(AssistantContent::text(text));
                }
                KadeAgentMessage::ToolCall { id, name, args } => {
                    flush(&mut turns, &mut user);
                    if let Ok(name) = ToolName::new(name.as_str()) {
                        assistant.push(AssistantContent::tool_call(&id.0, name, args.clone()));
                    }
                }
                KadeAgentMessage::ToolResult {
                    call_id,
                    name,
                    output,
                } => {
                    flush(&mut turns, &mut assistant);
                    if let Ok(name) = ToolName::new(name.as_str()) {
                        user.push(UserContent::ToolResult(ToolResult {
                            call: CallId::from_wire(&call_id.0),
                            name,
                            content: vec![ToolResultContent::text(&output.content)],
                            is_error: output.is_error,
                        }));
                    }
                }
                KadeAgentMessage::UiFeedback { text } => {
                    flush(&mut turns, &mut assistant);
                    user.push(UserContent::text(text));
                }
                KadeAgentMessage::Error { .. } => {}
            }
        }
        flush(&mut turns, &mut assistant);
        flush(&mut turns, &mut user);
        turns
    }

    /// Tool calls that don't have a matching result yet, in call order.
    pub fn pending_tool_calls(&self) -> Vec<(&ToolCallId, &str)> {
        let answered: HashSet<&ToolCallId> = self
            .messages
            .iter()
            .filter_map(|message| match message {
                KadeAgentMessage::ToolResult { call_id, .. } => Some(call_id),
                _ => None,
            })
            .collect();
        self.messages
            .iter()
            .filter_map(|message| match message {
                KadeAgentMessage::ToolCall { id, name, .. } if !answered.contains(id) => {
                    Some((id, name.as_str()))
                }
                _ => None,
            })
            .collect()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
    }

    /// Index of the oldest message sent to the model: the earliest user
    /// message from which the rest fits the budget. Cutting only at user
    /// messages keeps tool calls and their results together. The latest user
    /// message is always kept, even when it alone is over budget.
    fn context_start(&self) -> usize {
        let mut chars = 0;
        let mut start = None;
        for (index, message) in self.messages.iter().enumerate().rev() {
            chars += message.context_chars();
            if matches!(message, KadeAgentMessage::User { .. }) {
                if chars > self.max_context_chars && start.is_some() {
                    break;
                }
                start = Some(index);
            }
        }
        start.unwrap_or(0)
    }
}

/// Moves `content` into `turns` as one message, if there's any.
fn flush<C>(turns: &mut Vec<Message>, content: &mut Vec<C>)
where
    Message: From<Vec<C>>,
{
    if !content.is_empty() {
        turns.push(Message::from(std::mem::take(content)));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agent::message::AgentNotice;
    use crate::agent::tools::output::ToolOutput;

    fn user(text: &str) -> KadeAgentMessage {
        KadeAgentMessage::User {
            text: text.into(),
            context: None,
        }
    }

    fn call(id: &str) -> KadeAgentMessage {
        KadeAgentMessage::ToolCall {
            id: ToolCallId(id.into()),
            name: "read_schema".into(),
            args: json!({}),
        }
    }

    fn result(id: &str) -> KadeAgentMessage {
        KadeAgentMessage::ToolResult {
            call_id: ToolCallId(id.into()),
            name: "read_schema".into(),
            output: ToolOutput::ok("public.users", false),
        }
    }

    #[test]
    fn diagram_context_is_sent_after_the_user_text() {
        let mut history = KadeAgentHistoryManager::new(usize::MAX);
        history.push(KadeAgentMessage::User {
            text: "how do these relate?".into(),
            context: Some(crate::agent::message::SelectionContext {
                tables: vec!["public.orders".into()],
                text: "Tables the user selected: public.orders".into(),
            }),
        });
        let turns = history.to_request_history();
        let [Message::User { content }] = turns.as_slice() else {
            panic!("expected one user turn, got {turns:?}");
        };
        let texts: Vec<_> = content
            .iter()
            .filter_map(|part| match part {
                UserContent::Text(text) => Some(text.text.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            [
                "how do these relate?",
                "Tables the user selected: public.orders"
            ]
        );
    }

    #[test]
    fn groups_messages_into_provider_turns() {
        let mut history = KadeAgentHistoryManager::new(usize::MAX);
        history.push(user("list tables"));
        history.push(KadeAgentMessage::AssistantText {
            text: "Looking.".into(),
        });
        history.push(call("a"));
        history.push(call("b"));
        history.push(result("a"));
        history.push(result("b"));
        history.push(KadeAgentMessage::Error {
            notice: AgentNotice::alert("ui only"),
        });
        history.push(user("thanks"));

        let turns = history.to_request_history();
        assert_eq!(turns.len(), 3);
        assert!(matches!(&turns[1], Message::Assistant(turn) if turn.content.len() == 3));
        assert!(matches!(&turns[2], Message::User { content } if content.len() == 3));
    }

    #[test]
    fn pending_calls_are_those_without_results() {
        let mut history = KadeAgentHistoryManager::new(usize::MAX);
        history.push(user("hi"));
        history.push(call("a"));
        history.push(call("b"));
        history.push(result("a"));

        let pending = history.pending_tool_calls();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].0, &ToolCallId("b".into()));
    }

    #[test]
    fn trims_whole_turns_from_the_front() {
        let mut history = KadeAgentHistoryManager::new(10);
        history.push(user("an old question"));
        history.push(KadeAgentMessage::AssistantText {
            text: "an old answer".into(),
        });
        history.push(user("new"));

        let turns = history.to_request_history();
        assert_eq!(turns.len(), 1);
    }

    #[test]
    fn keeps_the_latest_user_message_even_over_budget() {
        let mut history = KadeAgentHistoryManager::new(1);
        history.push(user("a long question"));

        assert_eq!(history.to_request_history().len(), 1);
    }

    #[test]
    fn module_feedback_is_sent_as_a_user_turn() {
        let mut history = KadeAgentHistoryManager::new(usize::MAX);
        history.push(user("show me"));
        history.push(KadeAgentMessage::AssistantText {
            text: "draft".into(),
        });
        history.push(KadeAgentMessage::UiFeedback {
            text: "fix it".into(),
        });

        let turns = history.to_request_history();
        assert_eq!(turns.len(), 3);
        let Some(Message::User { content }) = turns.last() else {
            panic!("expected a user turn last, got {turns:?}");
        };
        assert!(matches!(&content[0], UserContent::Text(text) if text.text == "fix it"));
    }

    #[test]
    fn push_returns_increasing_ids() {
        let mut history = KadeAgentHistoryManager::new(usize::MAX);
        assert_eq!(history.push(user("a")), MessageId(0));
        assert_eq!(history.push(user("b")), MessageId(1));
    }

    #[test]
    fn clear_empties_the_history() {
        let mut history = KadeAgentHistoryManager::new(usize::MAX);
        history.push(user("a"));
        history.clear();
        assert!(history.messages().is_empty());
        assert!(history.to_request_history().is_empty());
    }

    #[test]
    fn tool_errors_keep_their_error_flag() {
        let mut history = KadeAgentHistoryManager::new(usize::MAX);
        history.push(user("hi"));
        history.push(call("a"));
        history.push(KadeAgentMessage::ToolResult {
            call_id: ToolCallId("a".into()),
            name: "read_schema".into(),
            output: ToolOutput::error("boom"),
        });

        let turns = history.to_request_history();
        let Some(Message::User { content }) = turns.last() else {
            panic!("expected a user turn last, got {turns:?}");
        };
        assert!(matches!(&content[0], UserContent::ToolResult(result) if result.is_error));
    }

    #[test]
    fn trimming_never_splits_a_call_from_its_result() {
        let mut history = KadeAgentHistoryManager::new(20);
        history.push(user("old"));
        history.push(call("a"));
        history.push(result("a"));
        history.push(user("new question"));
        history.push(call("b"));
        history.push(result("b"));

        let turns = history.to_request_history();
        // Starts at "new question": user, assistant (call b), user (result b).
        assert_eq!(turns.len(), 3);
        assert!(matches!(&turns[0], Message::User { content } if content.len() == 1));
    }

    #[test]
    fn pending_calls_keep_their_call_order() {
        let mut history = KadeAgentHistoryManager::new(usize::MAX);
        history.push(user("go"));
        for message in [call("c"), call("a"), result("c"), call("b")] {
            history.push(message);
        }
        let pending: Vec<&str> = history
            .pending_tool_calls()
            .into_iter()
            .map(|(id, _)| id.0.as_str())
            .collect();
        assert_eq!(pending, ["a", "b"]);
    }

    #[test]
    fn a_history_without_a_user_message_is_sent_whole() {
        let mut history = KadeAgentHistoryManager::new(1);
        history.push(KadeAgentMessage::AssistantText {
            text: "left over".into(),
        });
        assert_eq!(history.context_start(), 0);
        assert_eq!(history.to_request_history().len(), 1);
    }
}
