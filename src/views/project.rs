use dioxus::prelude::*;
use sqlx::{Column, Row};

use crate::components::{InputModel, InputSection, InputSubmission, Nav, OutputCanvas};
use crate::state::ProjectStateManager;

fn handle_input(
    mut projects: Signal<ProjectStateManager>,
    project_id: String,
    mut output: Signal<String>,
    input: InputSubmission,
) {
    if input.model == InputModel::Agent {
        output.set("Agent mode is not implemented yet.".to_string());
        return;
    }

    output.set("Running query...".to_string());
    let statement = input.value;

    spawn(async move {
        let project = projects.read().get_project(&project_id).cloned();
        let Some(mut project) = project else {
            output.set("Project not found.".to_string());
            return;
        };

        let query_result = project.query(&statement).await;
        let rendered_output = match query_result {
            Ok(rows) => format_query_rows(&rows),
            Err(error) => format!("Query failed: {error}"),
        };

        projects.with_mut(|manager| manager.update_project(&project_id, project));
        output.set(rendered_output);
    });
}

fn format_query_rows(rows: &[sqlx::postgres::PgRow]) -> String {
    let Some(first_row) = rows.first() else {
        return "Query returned no rows.".to_string();
    };

    let headers = first_row
        .columns()
        .iter()
        .map(|column| column.name())
        .collect::<Vec<_>>();
    let header_line = headers.join(" | ");
    let mut output = header_line.clone();
    output.push('\n');
    output.push_str(&"-".repeat(header_line.len()));

    for row in rows {
        let values = (0..row.columns().len())
            .map(|index| format_row_value(row, index))
            .collect::<Vec<_>>();
        output.push('\n');
        output.push_str(&values.join(" | "));
    }

    output
}

fn format_row_value(row: &sqlx::postgres::PgRow, index: usize) -> String {
    if let Ok(value) = row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<chrono::NaiveDateTime>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<String>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<bool>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<i16>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<i32>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<i64>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<f32>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<f64>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<Vec<u8>>, _>(index) {
        return value
            .map(|value| format!("{value:?}"))
            .unwrap_or_else(|| "NULL".to_string());
    }

    "<unsupported value>".to_string()
}

fn format_optional<T: std::fmt::Display>(value: Option<T>) -> String {
    value
        .map(|value| value.to_string())
        .unwrap_or_else(|| "NULL".to_string())
}

#[component]
pub fn ProjectPage(id: String) -> Element {
    let projects = use_context::<Signal<ProjectStateManager>>();
    let project_id = id.clone();
    let output = use_signal(|| "Run a SQL query to see results.".to_string());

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
                class: "flex min-h-screen w-full flex-col bg-background text-foreground",
                Nav {
                    project_name: name,
                    connected,
                }
                OutputCanvas { output: output() }
                InputSection {
                    on_submit: move |input| {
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
