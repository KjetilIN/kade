use std::time::{Duration, Instant};

use dioxus::prelude::*;

use crate::components::{
    use_toast, DeleteProjectDialog, InputModel, InputSection, InputSubmission, Nav, OutputCanvas,
    QueryOutput, QueryStats, SchemaBrowser,
};
use crate::db::driver::QueryError;
use crate::state::{ProjectStateManager, SettingsState};
use crate::Route;

fn handle_input(
    mut projects: Signal<ProjectStateManager>,
    project_id: String,
    mut output: Signal<QueryOutput>,
    mut stats: Signal<Option<QueryStats>>,
    input: InputSubmission,
    timeout: Duration,
    row_limit: usize,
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
        let query_result = project.query(&statement, timeout).await;
        let elapsed_ms = started.elapsed().as_millis();

        let rendered_output = match query_result {
            Ok(rows) => {
                stats.set(Some(QueryStats {
                    row_count: rows.len(),
                    elapsed_ms,
                }));
                // Stats reflect every row the query actually returned; only
                // the rendered table is capped to the configured row limit
                // (a future real-pagination feature replaces this cap).
                let capped = &rows[..rows.len().min(row_limit)];
                QueryOutput::from_rows(capped)
            }
            // A timeout gets its own wording so it reads distinctly from a
            // SQL error, without a separate UI state/component.
            Err(QueryError::Timeout { secs }) => {
                stats.set(None);
                QueryOutput::message(format!("Query timed out after {secs}s."))
            }
            Err(error @ QueryError::Sql(_)) => {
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
    let mut projects = use_context::<Signal<ProjectStateManager>>();
    let settings = use_context::<Signal<SettingsState>>();
    let mut toast = use_toast();
    let navigator = use_navigator();
    let mut confirming_delete = use_signal(|| false);
    let project_id = id.clone();
    let output = use_signal(|| QueryOutput::message("Run a SQL query to see results."));
    let stats = use_signal(|| None::<QueryStats>);
    let mut query = use_signal(String::new);
    let schema_loading = use_signal(|| true);
    let schema_error = use_signal(|| None::<String>);
    let mut insert_request = use_signal(|| None::<String>);

    use_effect(move || {
        let project_id = project_id.clone();
        let mut projects = projects;
        let mut toast = toast;
        let mut schema_loading = schema_loading;
        let mut schema_error = schema_error;

        spawn(async move {
            let project = projects.read().get_project(&project_id).cloned();
            let Some(mut project) = project else {
                schema_loading.set(false);
                return;
            };

            if project.is_connected() {
                schema_loading.set(false);
                return;
            }

            if project.connect().await.is_ok() {
                // Best-effort: a stale/missing schema cache doesn't block
                // using the connection, so a failure here is a warning, not
                // a hard error.
                if let Err(error) = project.refresh_schema().await {
                    schema_error.set(Some(error.to_string()));
                    toast.warning(format!("Could not fetch database schema: {error}"));
                } else {
                    schema_error.set(None);
                }
                projects.with_mut(|manager| manager.update_project(&project_id, project));
            }
            schema_loading.set(false);
        });
    });

    let project = projects.read().get_project(&id).map(|project| {
        (
            project.name().to_string(),
            project.is_connected(),
            project.database_name().to_string(),
            project.schema().cloned(),
        )
    });
    let project_id_for_input = id.clone();
    let project_id_for_delete = id;

    match project {
        Some((name, connected, database_name, schema)) => rsx! {
            if confirming_delete() {
                DeleteProjectDialog {
                    project_name: name.clone(),
                    on_cancel: move |()| confirming_delete.set(false),
                    on_confirm: move |()| {
                        let result = projects
                            .with_mut(|manager| manager.delete_project(&project_id_for_delete));
                        confirming_delete.set(false);
                        match result {
                            Ok(()) => {
                                navigator.push(Route::Home {});
                            }
                            Err(error) => {
                                toast.error(format!("Could not delete project: {error}"));
                            }
                        }
                    },
                }
            }
            div {
                class: "flex min-h-screen w-full flex-col overflow-hidden bg-bg text-fg",
                style: "height: 100vh;",
                Nav {
                    project_name: name,
                    connected,
                    database_name,
                    on_delete: move |()| confirming_delete.set(true),
                }
                div { class: "flex min-h-0 flex-1",
                    SchemaBrowser {
                        project_id: project_id_for_input.clone(),
                        connected,
                        loading: schema_loading,
                        error: schema_error,
                        on_insert: move |text| insert_request.set(Some(text)),
                    }
                    OutputCanvas {
                        query: query(),
                        output: output(),
                        stats: stats(),
                    }
                }
                InputSection {
                    insert_request,
                    schema,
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
                            settings.read().query_timeout(),
                            settings.read().default_row_limit as usize,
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
