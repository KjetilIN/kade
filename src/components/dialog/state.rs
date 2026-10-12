use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    None,
    NewProject,
    OpenProject,
    Settings,
}

#[derive(Clone, Copy)]
pub struct DialogState(pub Signal<DialogKind>);

pub fn use_dialog() -> DialogState {
    use_context::<DialogState>()
}
