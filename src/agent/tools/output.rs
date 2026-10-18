/// A tool's result. Failures the model can fix (e.g. a SQL syntax error)
/// are returned here with `is_error` set rather than as a Rust error, so the
/// model gets to retry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    /// The text the model sees as the tool result.
    pub content: String,
    pub is_error: bool,
    /// The content was cut to fit the row/size limit.
    pub truncated: bool,
}

impl ToolOutput {
    pub fn ok(content: impl Into<String>, truncated: bool) -> Self {
        Self {
            content: content.into(),
            is_error: false,
            truncated,
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self {
            content: message.into(),
            is_error: true,
            truncated: false,
        }
    }
}
