use dioxus::prelude::*;

use crate::components::dialog::host::{use_dialog, DialogKind, RenameTarget};
use crate::components::dialog::Dialog;
use crate::components::IconPencil;
use crate::state::ProjectStateManager;
use crate::Route;

#[component]
pub fn OpenProjectDialog() -> Element {
    let mut dialog = use_dialog();
    let projects = use_context::<Signal<ProjectStateManager>>();
    let mut rename_target = use_context::<RenameTarget>();
    let navigator = use_navigator();
    let mut saved_projects: Vec<(String, String)> = projects
        .read()
        .list_projects()
        .values()
        .map(|project| (project.id().to_string(), project.name().to_string()))
        .collect();
    saved_projects.sort_by_key(|project| project.1.to_lowercase());

    rsx! {
        Dialog {
            title: "Open Project".to_string(),
            on_close: move |_| dialog.0.set(DialogKind::None),

            div { class: "flex min-w-80 flex-col gap-2",
                if saved_projects.is_empty() {
                    p { class: "py-4 text-sm text-fg-muted", "No saved projects yet." }
                }
                for (project_id, project_name) in saved_projects {
                    div { class: "flex w-full items-stretch gap-2",
                        button {
                            class: "flex flex-1 flex-col items-start rounded-[6px] border border-border px-3 py-2 text-left font-sans transition hover:border-accent-border hover:bg-bg",
                            onclick: {
                                let project_id = project_id.clone();
                                move |_| {
                                    dialog.0.set(DialogKind::None);
                                    navigator.push(Route::ProjectPage { id: project_id.clone() });
                                }
                            },
                            span { class: "text-sm font-medium text-fg", "{project_name}" }
                        }
                        button {
                            class: "rounded-[6px] border border-border px-2.5 text-fg-faint transition hover:border-accent-border hover:text-fg",
                            aria_label: "Rename {project_name}",
                            title: "Rename project",
                            onclick: move |_| {
                                rename_target.0.set(Some((project_id.clone(), true)));
                                dialog.0.set(DialogKind::RenameProject);
                            },
                            IconPencil { class: "h-3.5 w-3.5" }
                        }
                    }
                }
            }
        }
    }
}
