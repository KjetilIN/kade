//! The agent's limits and its system prompt.

use crate::agent::a2ui::UI_PROMPT;
use crate::agent::tools::effect::PermissionMode;

/// Max model calls per user turn, so a looping model can't run forever.
const DEFAULT_MAX_ITERATIONS: usize = 25;

/// History budget in characters, roughly 50k tokens.
const DEFAULT_MAX_CONTEXT_CHARS: usize = 200_000;

pub const DEFAULT_SYSTEM_PROMPT: &str = "You are Kade's database assistant, connected to the \
user's Postgres database. Use read_schema to see which tables exist, read_table_columns to \
learn a table's columns before querying it, and select_query to answer questions with real \
data. Prefer small, targeted queries (LIMIT, \
aggregates). When you show SQL to the user, make it correct for Postgres. Be concise. \
Don't narrate your steps or announce which tool you're about to call: call tools without \
commentary, and only write text for the final answer or when you need to ask the user \
something. The user also sees the schema as a diagram: use find_join_path before joining \
across several tables, show_in_diagram to draw a few tables in the chat when a picture answers best, and propose_note to \
save a fact you verified about a table for later conversations. The user can organise \
tables into named groups and pin notes to tables and columns: when they mention a group or \
domain by name, call read_groups; call read_notes to check what's been noted, and when a \
note informs your answer, say so. For questions about data quality or what the data \
looks like, call profile_schema first and answer from its summary; it already checks every \
table, so only run your own queries to dig into one specific finding.";

/// Appended to the system prompt in read-only mode.
pub const READ_ONLY_PROMPT: &str = "You can't change the database. When the user asks for a \
change, write the SQL (INSERT, UPDATE, DELETE or DDL) for them to run themselves in the \
query editor, and say that you can't run it.";

/// Appended to the system prompt by default: writes wait for approval.
pub const ASK_BEFORE_WRITE_PROMPT: &str = "To change data or the schema, call \
execute_statement with one statement. The user sees the exact SQL and approves every call. \
For an UPDATE or DELETE, pass preview_sql so they see the rows it would change. \
If they decline, don't run the same statement again — ask what they want instead.";

/// Appended to the system prompt when the user allowed destructive queries.
pub const ALLOW_WRITES_PROMPT: &str = "To change data or the schema, call execute_statement \
with one statement. It runs straight away without asking the user, so only run changes \
they clearly asked for, and confirm in chat first before deleting data or dropping \
anything.";

#[derive(Debug, Clone)]
pub struct AgentConfig {
    /// Max model calls per user turn, so a looping model can't run forever.
    pub max_iterations: usize,
    pub system_prompt: String,
    pub permission_mode: PermissionMode,
    /// Budget passed to the history manager.
    pub max_context_chars: usize,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_iterations: DEFAULT_MAX_ITERATIONS,
            system_prompt: DEFAULT_SYSTEM_PROMPT.to_string(),
            permission_mode: PermissionMode::ReadOnly,
            max_context_chars: DEFAULT_MAX_CONTEXT_CHARS,
        }
    }
}

impl AgentConfig {
    /// The system prompt, how to answer with interactive modules, and what
    /// the current permission mode lets the agent do about writes.
    pub fn preamble(&self) -> String {
        let write_policy = match self.permission_mode {
            PermissionMode::ReadOnly => READ_ONLY_PROMPT,
            PermissionMode::AskBeforeWrite => ASK_BEFORE_WRITE_PROMPT,
            PermissionMode::AllowWrites => ALLOW_WRITES_PROMPT,
        };
        format!("{}\n\n{UI_PROMPT}\n\n{write_policy}", self.system_prompt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(permission_mode: PermissionMode) -> AgentConfig {
        AgentConfig {
            permission_mode,
            ..AgentConfig::default()
        }
    }

    #[test]
    fn the_default_config_is_read_only() {
        assert_eq!(
            AgentConfig::default().permission_mode,
            PermissionMode::ReadOnly
        );
    }

    #[test]
    fn the_preamble_ends_with_each_modes_write_policy() {
        for (mode, policy) in [
            (PermissionMode::ReadOnly, READ_ONLY_PROMPT),
            (PermissionMode::AskBeforeWrite, ASK_BEFORE_WRITE_PROMPT),
            (PermissionMode::AllowWrites, ALLOW_WRITES_PROMPT),
        ] {
            let preamble = config(mode).preamble();
            assert!(preamble.starts_with(DEFAULT_SYSTEM_PROMPT), "{mode:?}");
            assert!(preamble.ends_with(policy), "{mode:?}");
        }
    }

    #[test]
    fn a_custom_system_prompt_keeps_the_write_policy() {
        let config = AgentConfig {
            system_prompt: "Be brief.".into(),
            ..AgentConfig::default()
        };
        assert_eq!(
            config.preamble(),
            format!("Be brief.\n\n{UI_PROMPT}\n\n{READ_ONLY_PROMPT}")
        );
    }
}
