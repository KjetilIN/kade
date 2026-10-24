//! Restrictions live here rather than in separate agents: every tool has an
//! effect, and the session's permission mode decides what to do with it.

use crate::sql::classify::StatementKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolEffect {
    ReadOnly,
    /// INSERT/UPDATE/DELETE.
    Mutating,
    /// DDL, DROP, TRUNCATE — or anything that can't be classified.
    Destructive,
}

impl From<StatementKind> for ToolEffect {
    fn from(kind: StatementKind) -> Self {
        match kind {
            StatementKind::ReadOnly => Self::ReadOnly,
            StatementKind::Mutating => Self::Mutating,
            StatementKind::Destructive => Self::Destructive,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PermissionMode {
    #[default]
    ReadOnly,
    /// The default for a project's agent: it may propose writes, and each
    /// one waits for the user's approval.
    AskBeforeWrite,
    /// The user allowed destructive queries in Settings > Agent (#127):
    /// writes run without asking.
    AllowWrites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionDecision {
    Allow,
    /// Pause and ask the user to approve the call.
    Ask,
    Deny,
}

/// Reads always run. Writes are denied in read-only mode, wait for the
/// user's approval in ask mode, and run straight away when allowed.
pub const fn decide(effect: ToolEffect, mode: PermissionMode) -> PermissionDecision {
    match (effect, mode) {
        (ToolEffect::ReadOnly, _) | (_, PermissionMode::AllowWrites) => PermissionDecision::Allow,
        (_, PermissionMode::ReadOnly) => PermissionDecision::Deny,
        (_, PermissionMode::AskBeforeWrite) => PermissionDecision::Ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_are_always_allowed() {
        assert_eq!(
            decide(ToolEffect::ReadOnly, PermissionMode::ReadOnly),
            PermissionDecision::Allow
        );
        assert_eq!(
            decide(ToolEffect::ReadOnly, PermissionMode::AskBeforeWrite),
            PermissionDecision::Allow
        );
    }

    #[test]
    fn writes_are_denied_in_read_only_mode() {
        assert_eq!(
            decide(ToolEffect::Mutating, PermissionMode::ReadOnly),
            PermissionDecision::Deny
        );
        assert_eq!(
            decide(ToolEffect::Destructive, PermissionMode::ReadOnly),
            PermissionDecision::Deny
        );
    }

    #[test]
    fn writes_run_without_asking_once_allowed() {
        assert_eq!(
            decide(ToolEffect::Destructive, PermissionMode::AllowWrites),
            PermissionDecision::Allow
        );
    }

    #[test]
    fn writes_need_approval_in_ask_mode() {
        assert_eq!(
            decide(ToolEffect::Destructive, PermissionMode::AskBeforeWrite),
            PermissionDecision::Ask
        );
    }
}
