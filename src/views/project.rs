use std::time::{Duration, Instant};

use dioxus::prelude::*;

use crate::components::{
    use_toast, DeleteProjectDialog, InputModel, InputSection, InputSubmission, Nav, OutputCanvas,
    QueryOutput, QueryStats, SchemaBrowser,
};
use crate::db::driver::QueryError;
use crate::sql::statements::split_statements;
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

        let statements = split_statements(&statement);
        let Some(rendered_output) =
            run_statements(&mut project, &statements, timeout, row_limit, stats).await
        else {
            output.set(QueryOutput::message("Nothing to run."));
            return;
        };

        projects.with_mut(|manager| manager.update_project(&project_id, project));
        output.set(rendered_output);
    });
}

/// Runs every statement in order, stopping at the first failure. Returns
/// `None` only when `statements` is empty (e.g. the submission was entirely
/// a comment) — nothing to report either way. The single-statement case
/// keeps its original wording ("Query failed: ...") for both success stats
/// and error messages; a genuinely multi-statement submission gets the
/// "Statement N ..." wording instead (#78).
// Captures a Dioxus `Signal` across an `.await`; Dioxus runs futures on a
// single-threaded local executor, so `Send` is never actually required here
// (same situation as `schema_browser::do_refresh`).
#[allow(clippy::future_not_send)]
async fn run_statements(
    project: &mut crate::state::ProjectState,
    statements: &[String],
    timeout: Duration,
    row_limit: usize,
    mut stats: Signal<Option<QueryStats>>,
) -> Option<QueryOutput> {
    if statements.is_empty() {
        return None;
    }

    let started = Instant::now();
    let mut last_rows: Vec<sqlx::postgres::PgRow> = Vec::new();
    let mut failure: Option<(usize, QueryError)> = None;

    for (index, stmt) in statements.iter().enumerate() {
        match project.query(stmt, timeout).await {
            Ok(rows) => last_rows = rows,
            Err(error) => {
                failure = Some((index + 1, error));
                break;
            }
        }
    }
    let elapsed_ms = started.elapsed().as_millis();

    if let Some((index, error)) = failure {
        stats.set(None);
        let message = if statements.len() == 1 {
            match error {
                QueryError::Timeout { secs } => format!("Query timed out after {secs}s."),
                QueryError::Sql(_) => format!("Query failed: {error}"),
            }
        } else {
            match error {
                QueryError::Timeout { secs } => {
                    format!("Statement {index} timed out after {secs}s.")
                }
                QueryError::Sql(_) => format!("Statement {index} failed: {error}"),
            }
        };
        return Some(QueryOutput::message(message));
    }

    stats.set(Some(QueryStats {
        row_count: last_rows.len(),
        elapsed_ms,
        statement_count: statements.len(),
    }));
    // Stats reflect every row the last statement actually returned; only
    // the rendered table is capped to the configured row limit (a future
    // real-pagination feature replaces this cap).
    let capped = &last_rows[..last_rows.len().min(row_limit)];
    Some(QueryOutput::from_rows(capped))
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
