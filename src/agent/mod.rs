//! Agent-side building blocks. There's no agent runtime or real provider
//! integration yet — this holds the slash-command parsing and the mock
//! provider/model catalog the composer's UI is built against ahead of them.

pub mod commands;
pub mod providers;
