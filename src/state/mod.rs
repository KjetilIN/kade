mod storage;

mod project;
pub use project::{ProjectState, ProjectStateManager};

mod settings;
pub use settings::{AccentColor, SettingsState, MAX_FONT_SIZE, MIN_FONT_SIZE};
