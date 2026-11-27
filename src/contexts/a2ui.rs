//! What the chat's `a2ui` modules need from the project page, provided
//! as a context so it doesn't have to be threaded through the transcript's
//! Markdown components.

use dioxus::prelude::*;

use crate::db::profile::Profile;
use crate::db::schema::{JoinPath, SchemaSnapshot};
use crate::session::a2ui::ModuleSession;

#[derive(Clone, Copy)]
pub struct ModuleHost {
    /// Control values and query results.
    pub session: ModuleSession,
    /// The project's schema, for `schema_table` and `join_path`.
    pub schema: Memo<Option<SchemaSnapshot>>,
    /// The latest data-quality profile, for `health`.
    pub profile: Signal<Option<Profile>>,
    /// Whether the agent is working: quick replies wait until it's done.
    pub agent_running: Signal<bool>,
    /// Puts SQL in the composer, in SQL mode.
    pub open_sql: Callback<String>,
    /// Runs SQL in the Query tab, as if typed into the composer.
    pub run_sql: Callback<String>,
    /// Sends text to the agent as the user's next message.
    pub reply: Callback<String>,
    /// Opens these tables (`schema.table` keys) on the diagram, with a
    /// caption.
    pub show_tables: Callback<(Vec<String>, String)>,
    /// Lights up a join path on the diagram and shows it.
    pub show_join_path: Callback<JoinPath>,
}
