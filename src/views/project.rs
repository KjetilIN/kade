use dioxus::prelude::*;

use crate::components::Nav;
use crate::state::ProjectStateManager;

#[component]
pub fn ProjectPage(id: String) -> Element {
    let projects = use_context::<Signal<ProjectStateManager>>();
    let project_id = id.clone();

    use_effect(move || {
        let project_id = project_id.clone();
        let mut projects = projects;

        spawn(async move {
            let project = projects.read().get_project(&project_id).cloned();
            let Some(mut project) = project else {
                return;
            };

            if project.is_connected() {
                return;
            }

            if project.connect().await.is_ok() {
                projects.with_mut(|manager| manager.update_project(&project_id, project));
            }
        });
    });

    let project = projects
        .read()
        .get_project(&id)
        .map(|project| (project.name().to_string(), project.is_connected()));

    match project {
        Some((name, connected)) => rsx! {
            div {
                class: "min-h-screen w-full bg-background text-foreground",
                Nav {
                    project_name: name,
                    connected,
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
