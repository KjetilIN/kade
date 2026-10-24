use dioxus::prelude::*;

use crate::components::dialog::{use_dialog, Dialog, DialogKind, RenameTarget};
use crate::state::ProjectStateManager;

#[component]
pub fn RenameProjectDialog() -> Element {
    let mut dialog = use_dialog();
    let mut target = use_context::<RenameTarget>();
    let mut projects = use_context::<Signal<ProjectStateManager>>();

    let (project_id, return_to_open) = target.0.read().clone().unwrap_or_default();
    let current_name = projects
        .read()
        .get_project(&project_id)
        .map(|project| project.name().to_string())
        .unwrap_or_default();

    let mut name = use_signal(|| current_name.clone());
    let mut error = use_signal(|| None::<String>);

    let mut close = move || {
        target.0.set(None);
        dialog.0.set(if return_to_open {
            DialogKind::OpenProject
        } else {
            DialogKind::None
        });
    };

    let submit_id = project_id;

    rsx! {
        Dialog {
            title: "Rename project".to_string(),
            on_close: move |()| close(),

            form {
                class: "flex min-w-80 flex-col gap-5",
                onsubmit: move |event| {
                    event.prevent_default();
                    let result = projects
                        .with_mut(|manager| manager.rename_project(&submit_id, &name()));
                    match result {
                        Ok(()) => {
                            projects.with_mut(ProjectStateManager::save);
                            close();
                        }
                        Err(rename_error) => error.set(Some(rename_error.to_string())),
                    }
                },
                div { class: "flex flex-col gap-2",
                    label {
                        r#for: "rename-project-name",
                        class: "text-[12px] font-medium text-fg-muted",
                        "Name"
                    }
                    input {
                        id: "rename-project-name",
                        class: "w-full rounded-[6px] border border-border bg-bg px-3.5 py-2.5 font-mono text-sm text-fg outline-none transition placeholder:text-fg-faint focus:border-accent-border focus:ring-2 focus:ring-accent/10",
                        name: "name",
                        value: "{name}",
                        placeholder: "Enter a project name",
                        autofocus: true,
                        oninput: move |event| {
                            name.set(event.value());
                            error.set(None);
                        },
                    }
                }

                if let Some(message) = error() {
                    p { class: "text-sm text-error", "{message}" }
                }

                div { class: "flex items-center justify-end gap-2",
                    button {
                        r#type: "button",
                        class: "rounded-[6px] border border-border px-4 py-2.5 text-sm text-fg transition",
                        onclick: move |_| close(),
                        "Cancel"
                    }
                    button {
                        r#type: "submit",
                        class: "rounded-[6px] border border-accent-border bg-accent px-4 py-2.5 text-sm font-medium text-bg transition hover:opacity-90 focus:outline-none focus:ring-2 focus:ring-accent/30",
                        "Rename"
                    }
                }
            }
        }
    }
}
