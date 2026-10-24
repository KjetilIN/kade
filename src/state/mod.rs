mod storage;
pub use storage::SaveFailure;

mod credentials;
pub mod unlock;
pub use credentials::{delete_credential, load_credential, save_credential, unlock, StoreError};

mod project;
pub use project::{ProjectState, ProjectStateManager};

mod model_cache;
pub use model_cache::{key_fingerprint, now_secs, CachedModels, ModelCache};

mod keymap;
pub use keymap::{HotkeyBindings, HotkeyCommand, HotkeyScope};

mod settings;
pub use settings::{
    AccentColor, SettingsState, ThemeMode, MAX_DEFAULT_ROW_LIMIT, MAX_EDITOR_FONT_SIZE,
    MAX_FONT_SIZE, MAX_QUERY_TIMEOUT_SECS, MAX_TAB_WIDTH, MIN_DEFAULT_ROW_LIMIT,
    MIN_EDITOR_FONT_SIZE, MIN_FONT_SIZE, MIN_QUERY_TIMEOUT_SECS, MIN_TAB_WIDTH,
};

pub mod diagram;
pub mod notes;
pub mod profile_cache;
