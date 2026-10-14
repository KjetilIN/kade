use dioxus::prelude::*;

use super::state::{use_dialog, DialogKind};
use super::{CreateNewProjectDialog, OpenProjectDialog, RenameProjectDialog, SettingsDialog};

#[component]
pub fn DialogHost() -> Element {
    let mut dialog = use_dialog();
    let kind = *dialog.0.read();

    // Not mounting anything (rather than an invisible full-viewport overlay)
    // when no dialog is open is deliberate: a pre-mounted `fixed inset-0 z-50`
    // div toggled only via inline opacity/pointer-events sits on top of the
    // entire app, and if that click-through styling ever fails to apply, it
    // silently swallows every click in the app.
    if kind == DialogKind::None {
        return rsx! {};
    }

    let content = match kind {
        DialogKind::None => rsx! {},
        DialogKind::NewProject => rsx! { CreateNewProjectDialog { } },
        DialogKind::OpenProject => rsx! { OpenProjectDialog { } },
        DialogKind::RenameProject => rsx! { RenameProjectDialog { } },
        DialogKind::Settings => rsx! { SettingsDialog { } },
    };

    rsx! {
        div {
            class: "fixed inset-0 bg-backdrop/72 flex items-center justify-center z-50",
            onclick: move |_| dialog.0.set(DialogKind::None),

            {content}
        }
    }
}
