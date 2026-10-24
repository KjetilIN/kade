use crate::db::profile::Profile;
use crate::db::schema::SchemaSnapshot;
use crate::db::schema_graph::JoinPath;
use crate::state::diagram::DomainGroup;
use crate::state::notes::Note;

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
    /// Something the app shows or saves because of this call. Never sent to
    /// the model, which only sees `content`.
    pub ui: Option<UiAction>,
}

/// What a finished tool call asks the app to do, applied once per call by
/// the project page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    /// Highlight a join path on the diagram.
    ShowJoinPath(JoinPath),
    /// Draw these tables as a small diagram in the chat. `tables` is the
    /// schema cut down to them, as it was when the call ran.
    ShowTables {
        tables: SchemaSnapshot,
        caption: String,
    },
    /// Replace the diagram's domain groups and lay them out.
    SetGroups(Vec<DomainGroup>),
    /// Save a note the user approved.
    SaveNote(Note),
    /// Show a freshly computed cardinality and data-health profile.
    Profile(Box<Profile>),
}

impl ToolOutput {
    pub fn ok(content: impl Into<String>, truncated: bool) -> Self {
        Self {
            content: content.into(),
            is_error: false,
            truncated,
            ui: None,
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self {
            content: message.into(),
            is_error: true,
            truncated: false,
            ui: None,
        }
    }

    #[must_use]
    pub fn with_ui(mut self, action: UiAction) -> Self {
        self.ui = Some(action);
        self
    }
}
