use super::CreateNewProjectDialog;
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum DialogKind {
    None,
    NewProject,
}

#[derive(Clone, Copy)]
pub struct DialogState(pub Signal<DialogKind>);

pub fn use_dialog() -> DialogState {
    use_context::<DialogState>()
}

#[component]
pub fn DialogHost() -> Element {
    let mut dialog = use_dialog();
    let kind = *dialog.0.read();

    match kind {
        DialogKind::None => rsx! {},
        DialogKind::NewProject => rsx! {
            CreateNewProjectDialog { }
        },
    }
}
