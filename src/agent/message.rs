//! Kade's own conversation messages. These are what the UI renders and what
//! history stores; rig's message types only appear when history builds a
//! request (`KadeAgentHistoryManager::to_request_history`), so a provider or
//! rig change never ripples into the UI.

use crate::agent::tools::output::ToolOutput;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MessageId(pub u64);

/// The provider's id for one tool call — pairs a `ToolCall` with its
/// `ToolResult`, which providers require.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToolCallId(pub String);

#[derive(Debug, Clone)]
pub enum KadeAgentMessage {
    User {
        text: String,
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
        message: String,
    },
}

impl KadeAgentMessage {
    /// Rough size of what this message adds to the model's context.
    pub fn context_chars(&self) -> usize {
        match self {
            Self::User { text } | Self::AssistantText { text } => text.len(),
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
            message: "something went wrong".into(),
        };
        assert_eq!(error.context_chars(), 0);
    }
}
