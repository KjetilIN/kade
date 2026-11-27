//! Kade's own conversation messages. These are what the UI renders and what
//! history stores; rig's message types only appear when history builds a
//! request (`KadeAgentHistoryManager::to_request_history`), so a provider or
//! rig change never ripples into the UI.

use crate::agent::tools::output::ToolOutput;
use crate::agent::KadeAgentProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MessageId(pub u64);

/// The provider's id for one tool call — pairs a `ToolCall` with its
/// `ToolResult`, which providers require.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToolCallId(pub String);

/// How much a notice should stand out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeTier {
    /// A real failure: the turn didn't complete.
    Alert,
    /// A recoverable limit or conflict.
    Notice,
    /// User-initiated; nothing went wrong.
    Soft,
}

/// Something the user can do about a notice, offered as a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeAction {
    /// Settings → Providers → this provider, with its key field focused.
    OpenProviderSettings(KadeAgentProvider),
}

/// Why a turn ended early, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentNotice {
    pub tier: NoticeTier,
    pub message: String,
    pub action: Option<NoticeAction>,
}

impl AgentNotice {
    pub fn alert(message: impl Into<String>) -> Self {
        Self {
            tier: NoticeTier::Alert,
            message: message.into(),
            action: None,
        }
    }

    pub fn notice(message: impl Into<String>) -> Self {
        Self {
            tier: NoticeTier::Notice,
            message: message.into(),
            action: None,
        }
    }

    pub fn soft(message: impl Into<String>) -> Self {
        Self {
            tier: NoticeTier::Soft,
            message: message.into(),
            action: None,
        }
    }

    #[must_use]
    pub const fn with_action(mut self, action: NoticeAction) -> Self {
        self.action = Some(action);
        self
    }
}

/// Schema the user attached to a message by selecting tables on the
/// diagram (#212): sent to the model after the message, and shown as a chip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionContext {
    /// `schema.table` keys.
    pub tables: Vec<String>,
    /// The tables' columns and the keys between them, as the model sees it.
    pub text: String,
}

#[derive(Debug, Clone)]
pub enum KadeAgentMessage {
    User {
        text: String,
        context: Option<SelectionContext>,
    },
    AssistantText {
        text: String,
    },
    /// `name` is kept as the model sent it — it may not be a known tool.
    ToolCall {
        id: ToolCallId,
        name: String,
        args: serde_json::Value,
    },
    ToolResult {
        call_id: ToolCallId,
        name: String,
        output: ToolOutput,
    },
    /// Shown in the UI only; never sent to the model.
    Error {
        notice: AgentNotice,
    },
    /// Sent to the model only: why the answer before it had broken
    /// `a2ui` modules. The UI hides both this and that answer.
    UiFeedback {
        text: String,
    },
}

impl KadeAgentMessage {
    /// Rough size of what this message adds to the model's context.
    pub fn context_chars(&self) -> usize {
        match self {
            Self::User { text, context } => {
                text.len() + context.as_ref().map_or(0, |context| context.text.len())
            }
            Self::AssistantText { text } | Self::UiFeedback { text } => text.len(),
            Self::ToolCall { name, args, .. } => name.len() + args.to_string().len(),
            Self::ToolResult { output, .. } => output.content.len(),
            Self::Error { .. } => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn context_chars_counts_what_the_model_sees() {
        let text = KadeAgentMessage::User {
            text: "hello".into(),
            context: None,
        };
        assert_eq!(text.context_chars(), 5);

        let call = KadeAgentMessage::ToolCall {
            id: ToolCallId("a".into()),
            name: "read_schema".into(),
            args: json!({}),
        };
        assert_eq!(call.context_chars(), "read_schema".len() + "{}".len());

        let result = KadeAgentMessage::ToolResult {
            call_id: ToolCallId("a".into()),
            name: "read_schema".into(),
            output: ToolOutput::ok("public.users", false),
        };
        assert_eq!(result.context_chars(), "public.users".len());
    }

    #[test]
    fn ui_only_errors_take_no_context() {
        let error = KadeAgentMessage::Error {
            notice: AgentNotice::alert("something went wrong"),
        };
        assert_eq!(error.context_chars(), 0);
    }

    #[test]
    fn notice_constructors_set_the_tier() {
        assert_eq!(AgentNotice::alert("a").tier, NoticeTier::Alert);
        assert_eq!(AgentNotice::notice("b").tier, NoticeTier::Notice);
        let soft = AgentNotice::soft("c");
        assert_eq!(soft.tier, NoticeTier::Soft);
        assert_eq!(soft.action, None);
        assert_eq!(
            soft.with_action(NoticeAction::OpenProviderSettings(
                KadeAgentProvider::Anthropic
            ))
            .action,
            Some(NoticeAction::OpenProviderSettings(
                KadeAgentProvider::Anthropic
            ))
        );
    }
}
