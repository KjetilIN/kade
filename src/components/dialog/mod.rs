mod shell;
pub use shell::Dialog;

mod host;
pub use host::{use_dialog, DialogHost, DialogKind, DialogState};
