use std::collections::{HashMap, HashSet};

use dioxus::desktop::{use_global_shortcut, HotKeyState};
use dioxus::prelude::*;

use super::schema_tree::{
    filter_tree, format_row_estimate, qualified_table_identifier, quote_identifier,
    tree_from_snapshot, tree_is_empty, ColumnNode, SchemaNode, TableNode,
};
use crate::components::{use_toast, IconButton, IconChevron, IconRefresh};
use crate::state::ProjectStateManager;

#[derive(Clone, Copy)]
pub struct SchemaBrowserOpen(pub Signal<HashMap<String, bool>>);

/// Re-fetches the schema for `project_id` and, on success, writes it back
/// into `projects`. Returns the error message on failure (the caller
/// decides how to surface it — a toast for a background refresh, or the
/// browser's full error state for an initial load).
// Captures a Dioxus `Signal` across an `.await`; Dioxus runs futures on a
// single-threaded local executor, so `Send` is never actually required here
// (same situation as `create_new_project::connection::handle_create_project`).
#[allow(clippy::future_not_send)]
async fn do_refresh(
    project_id: &str,
    mut projects: Signal<ProjectStateManager>,
) -> Result<(), String> {
    let project = projects.read().get_project(project_id).cloned();
    let Some(mut project) = project else {
        return Ok(());
    };
    let result = project
        .refresh_schema()
        .await
        .map_err(|error| error.to_string());
    if result.is_ok() {
        projects.with_mut(|manager| manager.update_project(project_id, project));
    }
    result
}

#[component]
pub fn SchemaBrowser(
    project_id: String,
    connected: bool,
    mut loading: Signal<bool>,
    mut error: Signal<Option<String>>,
    on_insert: EventHandler<String>,
) -> Element {
    let projects = use_context::<Signal<ProjectStateManager>>();
    let mut toast = use_toast();
    let mut open_map = use_context::<SchemaBrowserOpen>();
    let collapsed_schemas = use_signal(HashSet::<String>::new);
    let mut expanded_tables = use_signal(HashSet::<String>::new);
    let mut refreshing = use_signal(|| false);
    let mut filter_text = use_signal(String::new);

    let is_open = open_map.0.read().get(&project_id).copied().unwrap_or(true);
    let effect_id = project_id.clone();
    use_effect(move || {
        let open = open_map.0.read().get(&effect_id).copied().unwrap_or(true);
        if !open {
            expanded_tables.write().clear();
        }
    });

    // Registered unconditionally (hooks must run in the same order every
    // render) even though it only acts while a project is connected —
    // matches `ProjectOptions`'s N/O shortcuts, scoped by this component's
    // lifetime rather than a global always-on handler.
    let shortcut_project_id = project_id.clone();
    let _ = use_global_shortcut("CmdOrCtrl+R", move |state| {
        if state == HotKeyState::Pressed && connected {
            let project_id = shortcut_project_id.clone();
            let mut toast = toast;
            spawn(async move {
                refreshing.set(true);
                if let Err(error) = do_refresh(&project_id, projects).await {
                    toast.warning(format!("Could not fetch database schema: {error}"));
                }
                refreshing.set(false);
            });
        }
    });

    let snapshot = projects
        .read()
        .get_project(&project_id)
        .and_then(|project| project.schema().cloned());
    let is_filtering = !filter_text().trim().is_empty();
    let tree = snapshot
        .as_ref()
        .map(tree_from_snapshot)
        .map(|tree| filter_tree(&tree, &filter_text()));
    let error_message = error();

    if !is_open {
        return rsx! {
            aside {
                id: "schema-browser",
                class: "flex w-8 flex-none flex-col items-center border-r border-border bg-surface py-2",
                IconButton {
                    aria_label: Some("Show schema browser".to_string()),
                    onclick: move |_| {
                        open_map.0.with_mut(|map| {
                            map.insert(project_id.clone(), true);
                        });
                    },
                    IconChevron { class: "h-4 w-4", open: false }
                }
            }
        };
    }

    let hide_id = project_id.clone();
    let refresh_id = project_id.clone();

    rsx! {
        aside {
            id: "schema-browser",
            class: "flex w-[260px] flex-none flex-col overflow-hidden border-r border-border bg-surface",
            div {
                class: "flex h-[42px] flex-none items-center justify-between border-b border-border px-3",
                div { class: "flex items-center gap-2",
                    span { class: "text-sm font-medium text-fg", "Schema" }
                    if refreshing() {
                        span { class: "text-[10px] text-fg-faint", "Refreshing…" }
                    }
                }
                div { class: "flex items-center gap-1",
                    IconButton {
                        aria_label: Some("Refresh schema".to_string()),
                        onclick: move |_| {
                            let project_id = refresh_id.clone();
                            spawn(async move {
                                refreshing.set(true);
                                if let Err(message) = do_refresh(&project_id, projects).await {
                                    toast.warning(format!("Could not fetch database schema: {message}"));
                                }
                                refreshing.set(false);
                            });
                        },
                        IconRefresh { class: "h-4 w-4" }
                    }
                    IconButton {
                        aria_label: Some("Hide schema browser".to_string()),
                        onclick: move |_| {
                            open_map.0.with_mut(|map| {
                                map.insert(hide_id.clone(), false);
                            });
                        },
                        IconChevron { class: "h-4 w-4 rotate-180", open: false }
                    }
                }
            }
            if connected && error_message.is_none() && !loading() {
                div { class: "flex-none border-b border-border px-3 py-2",
                    input {
                        id: "schema-browser-filter",
                        r#type: "text",
                        placeholder: "Filter tables…",
                        class: "w-full rounded-[6px] border border-border bg-bg px-2 py-1 text-xs text-fg outline-none placeholder:text-fg-faint",
                        value: "{filter_text}",
                        oninput: move |event| filter_text.set(event.value()),
                    }
                }
            }
            div { class: "min-h-0 flex-1 overflow-auto py-2",
                if !connected {
                    p { class: "px-3 text-xs text-fg-faint", "Not connected" }
                } else if loading() {
                    p { class: "px-3 text-xs text-fg-faint", "Loading schema…" }
                } else if let Some(message) = error_message {
                    div { class: "flex flex-col gap-2 px-3",
                        p { class: "text-xs text-fg-muted", "Could not load schema" }
                        p { class: "text-xs text-fg-faint", "{message}" }
                        button {
                            r#type: "button",
                            class: "self-start rounded-[6px] border border-border px-2 py-1 text-xs text-fg transition hover:bg-bg",
                            onclick: move |_| {
                                let project_id = project_id.clone();
                                spawn(async move {
                                    loading.set(true);
                                    error.set(None);
                                    if let Err(message) = do_refresh(&project_id, projects).await {
                                        error.set(Some(message.clone()));
                                        toast.warning(format!("Could not fetch database schema: {message}"));
                                    }
                                    loading.set(false);
                                });
                            },
                            "Retry"
                        }
                    }
                } else if tree.as_ref().is_none_or(tree_is_empty) {
                    p { class: "px-3 text-xs text-fg-faint",
                        if is_filtering { "No tables match your filter" } else { "No tables in this database" }
                    }
                } else if let Some(tree) = tree {
                    for schema in tree.schemas {
                        {schema_node(schema, collapsed_schemas, expanded_tables, is_filtering, on_insert)}
                    }
                }
            }
        }
    }
}

fn schema_node(
    schema: SchemaNode,
    mut collapsed: Signal<HashSet<String>>,
    expanded_tables: Signal<HashSet<String>>,
    force_expand: bool,
    on_insert: EventHandler<String>,
) -> Element {
    let name = schema.name.clone();
    let expanded = force_expand || !collapsed().contains(&name);
    let toggle_label = if expanded {
        format!("Collapse schema {name}")
    } else {
        format!("Expand schema {name}")
    };

    rsx! {
        div {
            "data-schema": "{schema.name}",
            button {
                r#type: "button",
                class: "flex w-full items-center gap-1 px-3 py-1 text-left text-xs text-fg hover:bg-fg/5",
                aria_expanded: expanded,
                aria_label: "{toggle_label}",
                onclick: move |_| {
                    let name = name.clone();
                    collapsed.with_mut(|set| {
                        if !set.remove(&name) {
                            set.insert(name);
                        }
                    });
                },
                IconChevron { class: "h-3.5 w-3.5 flex-none text-fg-faint", open: expanded }
                span { class: "truncate font-medium", "{schema.name}" }
            }
            if expanded {
                for table in schema.tables {
                    {table_node(&schema.name, &table, expanded_tables, force_expand, on_insert)}
                }
            }
        }
    }
}

fn table_key(schema: &str, table: &str) -> String {
    format!("{schema}.{table}")
}

fn toggle_set(set: &mut HashSet<String>, key: String) {
    if !set.remove(&key) {
        set.insert(key);
    }
}

fn table_node(
    schema_name: &str,
    table: &TableNode,
    mut expanded_tables: Signal<HashSet<String>>,
    force_expand: bool,
    on_insert: EventHandler<String>,
) -> Element {
    let key = table_key(schema_name, &table.name);
    let expanded = force_expand || expanded_tables().contains(&key);
    let toggle_label = if expanded {
        format!("Collapse table {key}")
    } else {
        format!("Expand table {key}")
    };
    let qualified_name = qualified_table_identifier(schema_name, &table.name);
    let insert_label = format!("Insert {qualified_name}");

    rsx! {
        div {
            "data-table": "{table.name}",
            div {
                class: "flex items-center gap-1 py-0.5 pl-6 pr-3 text-xs text-fg-muted hover:bg-fg/5",
                button {
                    r#type: "button",
                    class: "flex-none",
                    aria_expanded: expanded,
                    aria_label: "{toggle_label}",
                    onclick: move |_| {
                        let key = key.clone();
                        expanded_tables.with_mut(|set| toggle_set(set, key));
                    },
                    IconChevron { class: "h-3 w-3 text-fg-faint", open: expanded }
                }
                button {
                    r#type: "button",
                    class: "min-w-0 flex-1 truncate text-left font-mono",
                    aria_label: "{insert_label}",
                    onclick: move |_| on_insert.call(qualified_name.clone()),
                    "{table.name}"
                }
                if let Some(count) = table.approx_row_count {
                    span {
                        class: "flex-none text-[10px] text-fg-faint",
                        "{format_row_estimate(count)}"
                    }
                }
            }
            if expanded {
                for column in &table.columns {
                    {column_node(column, on_insert)}
                }
            }
        }
    }
}

fn column_node(column: &ColumnNode, on_insert: EventHandler<String>) -> Element {
    let insert_label = format!("Insert {}", column.name);
    let identifier = quote_identifier(&column.name);

    rsx! {
        div {
            class: "flex items-center gap-2 py-0.5 pl-12 pr-3 font-mono text-[11px]",
            "data-column": "{column.name}",
            button {
                r#type: "button",
                class: "min-w-0 truncate text-left text-fg",
                aria_label: "{insert_label}",
                onclick: move |_| on_insert.call(identifier.clone()),
                "{column.name}"
            }
            span { class: "truncate text-fg-faint", "{column.data_type}" }
            if column.is_primary_key {
                span {
                    class: "flex-none rounded-[3px] border border-border px-1 text-[9px] uppercase tracking-wide text-fg-muted",
                    "PK"
                }
            }
        }
    }
}
