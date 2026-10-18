mod shell;
pub use shell::Dialog;

mod create_new_project;
pub use create_new_project::CreateNewProjectDialog;

mod open_project;
pub use open_project::OpenProjectDialog;

mod rename_project;
pub use rename_project::RenameProjectDialog;

mod delete_project;
pub use delete_project::DeleteProjectDialog;

mod settings;
pub use settings::{SettingsWindowRoot, SettingsWindowRootProps};

mod state;
pub use state::{
    use_dialog, AnthropicKeyStatus, DialogKind, DialogState, ModelPickerRequest,
    OpenSettingsRequest, RefreshSchemaRequest, RenameTarget, SettingsShowGeneration,
    SettingsTarget, SettingsTargetRequest, SettingsWindowHandle,
};

mod dialog_host;
pub use dialog_host::DialogHost;
