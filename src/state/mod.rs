//! What kade keeps on disk under `~/.kade/`: projects, settings, keymaps,
//! and per-project diagram layouts, notes and profiles.

pub mod diagram;
mod keymap;
pub mod notes;
pub mod profile_cache;
mod project;
mod settings;
pub mod storage;

pub use keymap::{HotkeyBindings, HotkeyCommand, HotkeyScope};
pub use project::{ProjectState, ProjectStateManager};
pub use settings::{
    AccentColor, SettingsState, ThemeMode, MAX_DEFAULT_ROW_LIMIT, MAX_EDITOR_FONT_SIZE,
    MAX_FONT_SIZE, MAX_QUERY_TIMEOUT_SECS, MAX_TAB_WIDTH, MIN_DEFAULT_ROW_LIMIT,
    MIN_EDITOR_FONT_SIZE, MIN_FONT_SIZE, MIN_QUERY_TIMEOUT_SECS, MIN_TAB_WIDTH,
};
pub use storage::{now_secs, SaveFailure};
