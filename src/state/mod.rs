mod storage;
pub use storage::SaveFailure;

mod project;
pub use project::{ProjectState, ProjectStateManager};

mod settings;
pub use settings::{
    AccentColor, SettingsState, MAX_EDITOR_FONT_SIZE, MAX_FONT_SIZE, MAX_TAB_WIDTH,
    MIN_EDITOR_FONT_SIZE, MIN_FONT_SIZE, MIN_TAB_WIDTH,
};
