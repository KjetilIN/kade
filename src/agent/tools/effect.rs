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
    // No setting selects it yet; the approval flow is ready for when one does.
    #[allow(dead_code)]
    AskBeforeWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionDecision {
    Allow,
    /// Pause and ask the user to approve the call.
    Ask,
    Deny,
}

/// Reads always run; anything that writes is denied in read-only mode and
/// needs the user's approval otherwise.
pub const fn decide(effect: ToolEffect, mode: PermissionMode) -> PermissionDecision {
    match (effect, mode) {
        (ToolEffect::ReadOnly, _) => PermissionDecision::Allow,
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
    fn writes_need_approval_otherwise() {
        assert_eq!(
            decide(ToolEffect::Destructive, PermissionMode::AskBeforeWrite),
            PermissionDecision::Ask
        );
    }
}
