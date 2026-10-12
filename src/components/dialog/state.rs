use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    None,
    NewProject,
    OpenProject,
    RenameProject,
    Settings,
}

/// The project the rename dialog targets: `(project id, return_to_open_list)`.
/// When the flag is set, closing the rename dialog goes back to Open Project.
#[derive(Clone, Copy)]
pub struct RenameTarget(pub Signal<Option<(String, bool)>>);

#[derive(Clone, Copy)]
pub struct DialogState(pub Signal<DialogKind>);

pub fn use_dialog() -> DialogState {
    use_context::<DialogState>()
}
