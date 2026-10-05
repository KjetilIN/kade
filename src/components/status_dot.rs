//! Shared colors for connection-status indicator dots.

/// Green — connection established. Used by both the nav bar and the
/// create-project dialog.
pub(crate) const STATUS_DOT_COLOR_CONNECTED: &str = "#22c55e";

/// Gray — no active connection. Shown as "Disconnected" in the nav bar and
/// "Not tested" in the create-project dialog.
pub(crate) const STATUS_DOT_COLOR_INACTIVE: &str = "#6b7280";
