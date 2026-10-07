use std::time::Instant;

use dioxus::prelude::*;

use crate::components::{
    InputModel, InputSection, InputSubmission, Nav, OutputCanvas, QueryOutput, QueryStats,
};
use crate::state::ProjectStateManager;

fn handle_input(
    mut projects: Signal<ProjectStateManager>,
    project_id: String,
    mut output: Signal<QueryOutput>,
    mut stats: Signal<Option<QueryStats>>,
    input: InputSubmission,
) {
    if input.model == InputModel::Agent {
        output.set(QueryOutput::message("Agent mode is not implemented yet."));
        stats.set(None);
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

        let started = Instant::now();
        let query_result = project.query(&statement).await;
        let elapsed_ms = started.elapsed().as_millis();

        let rendered_output = match query_result {
            Ok(rows) => {
                stats.set(Some(QueryStats {
                    row_count: rows.len(),
                    elapsed_ms,
                }));
                QueryOutput::from_rows(&rows)
            }
            Err(error) => {
                stats.set(None);
                QueryOutput::message(format!("Query failed: {error}"))
            }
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
    let stats = use_signal(|| None::<QueryStats>);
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

    let project = projects.read().get_project(&id).map(|project| {
        (
            project.name().to_string(),
            project.is_connected(),
            project.database_name().to_string(),
        )
    });
    let project_id_for_input = id.clone();

    match project {
        Some((name, connected, database_name)) => rsx! {
            div {
                class: "flex min-h-screen w-full flex-col overflow-hidden bg-bg text-fg",
                style: "height: 100vh;",
                Nav {
                    project_id: id.clone(),
                    project_name: name,
                    connected,
                    database_name,
                }
                OutputCanvas {
                    query: query(),
                    output: output(),
                    stats: stats(),
                }
                InputSection {
                    on_submit: move |input: InputSubmission| {
                        if input.model == InputModel::Sql {
                            query.set(input.value.clone());
                        }
                        handle_input(
                            projects,
                            project_id_for_input.clone(),
                            output,
                            stats,
                            input,
                        );
                    },
                }
            }
        },
        None => rsx! {
            div {
                class: "flex min-h-screen items-center justify-center bg-bg text-fg",
                "Project not found"
            }
        },
    }
}
