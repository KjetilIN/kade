mod storage;
pub use storage::SaveFailure;

mod credentials;
// delete_credential has no caller yet — see its doc comment.
#[allow(unused_imports)]
pub use credentials::{delete_credential, load_credential, save_credential};

mod project;
pub use project::{ProjectState, ProjectStateManager};

mod settings;
pub use settings::{AccentColor, SettingsState, MAX_FONT_SIZE, MIN_FONT_SIZE};
