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

// Keep the backdrop always mounted: recreating this fixed, full-viewport
// element makes the webview allocate a new composited layer, which paints
// one solid-colored frame before the translucent overlay is ready.
// opacity: 0 keeps the layer warm (unlike display/visibility: none);
// pointer-events: none keeps it click-through while no dialog is open.
fn backdrop_style(kind: DialogKind) -> &'static str {
    match kind {
        DialogKind::None => "opacity: 0; pointer-events: none;",
        DialogKind::NewProject | DialogKind::OpenProject => "",
    }
}

#[component]
pub fn DialogHost() -> Element {
    let mut dialog = use_dialog();
    let kind = *dialog.0.read();

    let content = match kind {
        DialogKind::None => rsx! {},
        DialogKind::NewProject => rsx! { CreateNewProjectDialog { } },
        DialogKind::OpenProject => rsx! { OpenProjectDialog { } },
    };

    rsx! {
        div {
            class: "fixed inset-0 bg-background/80 flex items-center justify-center z-50",
            style: backdrop_style(kind),
            onclick: move |_| dialog.0.set(DialogKind::None),

            {content}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_is_hidden_but_mounted_when_no_dialog() {
        assert_eq!(
            backdrop_style(DialogKind::None),
            "opacity: 0; pointer-events: none;"
        );
    }

    #[test]
    fn backdrop_has_no_extra_style_when_dialog_open() {
        assert_eq!(backdrop_style(DialogKind::NewProject), "");
        assert_eq!(backdrop_style(DialogKind::OpenProject), "");
    }
}
