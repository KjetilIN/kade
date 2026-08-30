use dioxus::prelude::*;

use crate::state::ProjectStateManager;

#[component]
pub fn ProjectPage(id: String) -> Element {
    let projects = use_context::<Signal<ProjectStateManager>>();
    let project_name = projects
        .read()
        .get_project(&id)
        .map(|project| project.name().to_string());

    match project_name {
        Some(name) => rsx! {
            div {
                class: "min-h-screen bg-background text-foreground",
                header {
                    class: "flex h-14 items-center border-b border-foreground/10 px-6",
                    h1 {
                        class: "font-mono text-lg font-semibold",
                        "{name}"
                    }
                }
            }
        },
        None => rsx! {
            div {
                class: "flex min-h-screen items-center justify-center bg-background text-foreground",
                "Project not found"
            }
        },
    }
}
