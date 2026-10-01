use dioxus::prelude::*;

use crate::components::{
    InputModel, InputSection, InputSubmission, Nav, OutputCanvas, QueryOutput,
};
use crate::state::ProjectStateManager;

fn handle_input(
    mut projects: Signal<ProjectStateManager>,
    project_id: String,
    mut output: Signal<QueryOutput>,
    input: InputSubmission,
) {
    if input.model == InputModel::Agent {
        output.set(QueryOutput::message("Agent mode is not implemented yet."));
        return;
    }

    output.set(QueryOutput::message("Running query..."));
    let statement = input.value;

    spawn(async move {
        let project = projects.read().get_project(&project_id).cloned();
        let Some(mut project) = project else {
            output.set(QueryOutput::message("Project not found."));
            return;
        };

        let query_result = project.query(&statement).await;
        let rendered_output = match query_result {
            Ok(rows) => QueryOutput::from_rows(&rows),
            Err(error) => QueryOutput::message(format!("Query failed: {error}")),
        };

        projects.with_mut(|manager| manager.update_project(&project_id, project));
        output.set(rendered_output);
    });
}

#[component]
pub fn ProjectPage(id: String) -> Element {
    let projects = use_context::<Signal<ProjectStateManager>>();
    let project_id = id.clone();
    let output = use_signal(|| QueryOutput::message("Run a SQL query to see results."));
    let mut query = use_signal(String::new);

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
    let project_id_for_input = id.clone();

    match project {
        Some((name, connected)) => rsx! {
            div {
                class: "flex min-h-screen w-full flex-col overflow-hidden bg-background text-foreground",
                style: "height: 100vh;",
                Nav {
                    project_name: name,
                    connected,
                }
                OutputCanvas {
                    query: query(),
                    output: output(),
                    show_ai_chat: false,
                }
                InputSection {
                    on_submit: move |input: InputSubmission| {
                        query.set(input.value.clone());
                        handle_input(
                            projects,
                            project_id_for_input.clone(),
                            output,
                            input,
                        );
                    },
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
