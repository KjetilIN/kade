use super::{CreateNewProjectDialog, OpenProjectDialog};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum DialogKind {
    None,
    NewProject,
    OpenProject,
}

#[derive(Clone, Copy)]
pub struct DialogState(pub Signal<DialogKind>);

pub fn use_dialog() -> DialogState {
    use_context::<DialogState>()
}

#[component]
pub fn DialogHost() -> Element {
    let dialog = use_dialog();
    let kind = *dialog.0.read();

    match kind {
        DialogKind::None => rsx! {},
        DialogKind::NewProject => rsx! {
            CreateNewProjectDialog { }
        },
        DialogKind::OpenProject => rsx! {
            OpenProjectDialog { }
        },
    }
}
