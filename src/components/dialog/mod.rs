mod shell;
pub use shell::Dialog;

mod create_new_project;
pub use create_new_project::CreateNewProjectDialog;

mod open_project;
pub use open_project::OpenProjectDialog;

mod rename_project;
pub use rename_project::RenameProjectDialog;

mod settings;
pub use settings::SettingsDialog;

mod state;
pub use state::{use_dialog, DialogKind, DialogState, RenameTarget};

mod dialog_host;
pub use dialog_host::DialogHost;
