use dioxus::prelude::*;

use crate::components::dialog::host::{use_dialog, DialogKind};
use crate::components::dialog::Dialog;
use crate::state::ProjectStateManager;
use crate::Route;

#[component]
pub fn OpenProjectDialog() -> Element {
    let mut dialog = use_dialog();
    let projects = use_context::<Signal<ProjectStateManager>>();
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
            on_close: move |()| dialog.0.set(DialogKind::None),

            div { class: "flex min-w-80 flex-col gap-2",
                if saved_projects.is_empty() {
                    p { class: "py-4 text-sm text-fg-muted", "No saved projects yet." }
                }
                for (project_id, project_name) in saved_projects {
                    button {
                        class: "flex w-full flex-col items-start rounded-[6px] border border-border px-3 py-2 text-left font-sans transition hover:border-accent-border hover:bg-bg",
                        onclick: move |_| {
                            dialog.0.set(DialogKind::None);
                            navigator.push(Route::ProjectPage { id: project_id.clone() });
                        },
                        span { class: "text-sm font-medium text-fg", "{project_name}" }
                    }
                }
            }
        }
    }
}
