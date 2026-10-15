mod storage;
pub use storage::SaveFailure;

mod credentials;
// delete_credential has no caller yet — see its doc comment.
#[allow(unused_imports)]
pub use credentials::{delete_credential, load_credential, save_credential};

mod project;
pub use project::{ProjectState, ProjectStateManager};

mod keymap;
pub use keymap::{HotkeyBindings, HotkeyCommand};

mod settings;
pub use settings::{
    AccentColor, SettingsState, ThemeMode, MAX_DEFAULT_ROW_LIMIT, MAX_EDITOR_FONT_SIZE,
    MAX_FONT_SIZE, MAX_QUERY_TIMEOUT_SECS, MAX_TAB_WIDTH, MIN_DEFAULT_ROW_LIMIT,
    MIN_EDITOR_FONT_SIZE, MIN_FONT_SIZE, MIN_QUERY_TIMEOUT_SECS, MIN_TAB_WIDTH,
};
