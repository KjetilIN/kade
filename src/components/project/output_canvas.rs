use crate::components::project::error_display::QueryErrorDisplay;
use crate::components::{HexagonMark, IconGrid};
use crate::db::query_error::ClassifiedQueryError;
use dioxus::prelude::*;
use sqlx::{Column, Row};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputView {
    Query,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryOutput {
    Message(String),
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Error(ClassifiedQueryError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryStats {
    pub row_count: usize,
    pub elapsed_ms: u128,
    /// Number of statements run for this submission (#78). 1 for the
    /// common single-statement case, which keeps the existing "N rows"
    /// wording; a multi-statement submission shows "N statements" instead.
    pub statement_count: usize,
}

impl QueryOutput {
    pub fn message(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }

    pub fn from_rows(rows: &[sqlx::postgres::PgRow]) -> Self {
        let Some(first_row) = rows.first() else {
            return Self::message("Query returned no rows.");
        };

        let columns = first_row
            .columns()
            .iter()
            .map(|column| column.name().to_string())
            .collect::<Vec<_>>();
        let rows = rows
            .iter()
            .map(|row| {
                (0..row.columns().len())
                    .map(|index| format_row_value(row, index))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();

        Self::Table { columns, rows }
    }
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
        return value.map_or_else(|| "NULL".to_string(), |value| format!("{value:?}"));
    }

    "<unsupported value>".to_string()
}

fn format_optional<T: std::fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "NULL".to_string(), |value| value.to_string())
}

const fn tab_class(active: bool) -> &'static str {
    if active {
        "flex items-center gap-1.5 rounded-[6px] bg-surface px-3 py-1.5 text-xs font-medium text-fg"
    } else {
        "flex items-center gap-1.5 rounded-[6px] px-3 py-1.5 text-xs text-fg-muted transition hover:text-fg"
    }
}

fn render_query_output(output: QueryOutput, on_rerun: EventHandler<String>) -> Element {
    match output {
        QueryOutput::Message(message) => rsx! {
            pre {
                class: "text-sm text-fg",
                style: "white-space: pre-wrap; overflow-wrap: anywhere;",
                "{message}"
            }
        },
        QueryOutput::Error(error) => rsx! {
            QueryErrorDisplay { error, on_rerun }
        },
        QueryOutput::Table { columns, rows } => rsx! {
            table {
                class: "w-full min-w-max border-collapse text-left",
                thead {
                    tr {
                        for column in columns {
                            th {
                                class: "border-b border-border bg-surface px-3 py-2 text-xs font-semibold whitespace-nowrap text-fg",
                                "{column}"
                            }
                        }
                    }
                }
                tbody {
                    for row in rows {
                        tr {
                            for value in row {
                                td {
                                    class: "border-b border-border/50 px-3 py-2 text-sm whitespace-nowrap text-fg",
                                    "{value}"
                                }
                            }
                        }
                    }
                }
            }
        },
    }
}

#[component]
pub fn OutputCanvas(
    query: String,
    output: QueryOutput,
    stats: Option<QueryStats>,
    on_rerun: EventHandler<String>,
) -> Element {
    let mut active_view = use_signal(|| OutputView::Query);

    rsx! {
        main {
            class: "output-canvas flex min-h-0 w-full flex-1 flex-col overflow-hidden",
            div {
                id: "view-switcher",
                class: "flex h-[42px] flex-shrink-0 items-center gap-1 border-b border-border px-2",
                button {
                    r#type: "button",
                    class: tab_class(active_view() == OutputView::Query),
                    onclick: move |_| active_view.set(OutputView::Query),
                    IconGrid { class: "h-3.5 w-3.5" }
                    "Query"
                }
                button {
                    r#type: "button",
                    class: tab_class(active_view() == OutputView::Agent),
                    onclick: move |_| active_view.set(OutputView::Agent),
                    HexagonMark { class: "h-3.5 w-3.5" }
                    "Agent"
                }
            }
            div {
                class: "output-scroll flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-4",
                {match active_view() {
                    OutputView::Query => rsx! {
                        if !query.is_empty() {
                            span { class: "truncate font-mono text-[10px] uppercase tracking-wide text-fg-faint", "LATEST QUERY · {query}" }
                        }
                        {render_query_output(output, on_rerun)}
                        if let Some(stats) = stats {
                            p { class: "text-xs text-fg-faint",
                                if stats.statement_count > 1 {
                                    "{stats.statement_count} statements executed in {stats.elapsed_ms}ms"
                                } else {
                                    "{stats.row_count} rows · {stats.elapsed_ms}ms"
                                }
                            }
                        }
                    },
                    OutputView::Agent => rsx! {
                        p {
                            class: "text-sm text-fg-muted",
                            "Agent mode is not implemented yet."
                        }
                    },
                }}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_optional_none_is_null() {
        assert_eq!(format_optional::<i32>(None), "NULL");
        assert_eq!(format_optional::<String>(None), "NULL");
    }

    #[test]
    fn format_optional_formats_some_values() {
        assert_eq!(format_optional(Some(42_i64)), "42");
        assert_eq!(format_optional(Some(1.5_f64)), "1.5");
        assert_eq!(format_optional(Some(true)), "true");
        assert_eq!(format_optional(Some("text".to_string())), "text");
    }

    #[test]
    fn format_optional_keeps_empty_string_distinct_from_null() {
        assert_eq!(format_optional(Some(String::new())), "");
    }
}
