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
    saved_projects.sort_by(|left, right| left.1.to_lowercase().cmp(&right.1.to_lowercase()));

    rsx! {
        Dialog {
            title: "Open Project".to_string(),
            on_close: move |_| dialog.0.set(DialogKind::None),

            div { class: "flex min-w-80 flex-col gap-2",
                if saved_projects.is_empty() {
                    p { class: "py-4 text-sm text-foreground/60", "No saved projects yet." }
                }
                for (project_id, project_name) in saved_projects {
                    button {
                        class: "flex w-full flex-col items-start rounded-md border border-foreground/15 px-3 py-2 text-left transition hover:border-foreground/50 hover:bg-foreground/5",
                        onclick: move |_| {
                            dialog.0.set(DialogKind::None);
                            navigator.push(Route::ProjectPage { id: project_id.clone() });
                        },
                        span { class: "text-sm font-medium", "{project_name}" }
                    }
                }
            }
        }
    }
}
