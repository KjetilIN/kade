use dioxus::prelude::*;
use sqlx::{Column, Row};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputTab {
    Query,
    Output,
    AiChat,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QueryOutput {
    Message(String),
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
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

fn tab_style(active: bool) -> &'static str {
    if active {
        "border: none; border-bottom: 2px solid var(--color-foreground); background: transparent; color: var(--color-foreground); cursor: pointer; padding: 0.625rem 0.75rem; font-size: 0.75rem;"
    } else {
        "border: none; border-bottom: 2px solid transparent; background: transparent; color: color-mix(in srgb, var(--color-foreground) 55%, transparent); cursor: pointer; padding: 0.625rem 0.75rem; font-size: 0.75rem;"
    }
}

fn render_query_output(output: QueryOutput) -> Element {
    match output {
        QueryOutput::Message(message) => rsx! {
            pre {
                class: "text-sm text-foreground",
                style: "white-space: pre-wrap; overflow-wrap: anywhere;",
                "{message}"
            }
        },
        QueryOutput::Table { columns, rows } => rsx! {
            table {
                style: "width: 100%; min-width: max-content; border-collapse: collapse; text-align: left;",
                thead {
                    tr {
                        for column in columns {
                            th {
                                style: "border-bottom: 1px solid color-mix(in srgb, var(--color-foreground) 20%, transparent); padding: 0.5rem 0.75rem; font-size: 0.75rem; font-weight: 600; white-space: nowrap;",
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
                                    style: "border-bottom: 1px solid color-mix(in srgb, var(--color-foreground) 10%, transparent); padding: 0.5rem 0.75rem; font-size: 0.875rem; white-space: nowrap;",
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
pub fn OutputCanvas(query: String, output: QueryOutput, show_ai_chat: bool) -> Element {
    let mut active_tab = use_signal(|| OutputTab::Output);

    rsx! {
        main {
            class: "output-canvas w-full",
            style: "height: calc(100vh - 7.125rem); flex: 0 0 auto; min-height: 0; display: flex; flex-direction: column; overflow: hidden; border: 1px solid color-mix(in srgb, var(--color-foreground) 25%, transparent); border-radius: 0.5rem;",
            div {
                style: "display: flex; flex-shrink: 0; align-items: center; gap: 0.25rem; border-bottom: 1px solid color-mix(in srgb, var(--color-foreground) 15%, transparent); padding: 0 0.5rem;",
                button {
                    r#type: "button",
                    style: tab_style(active_tab() == OutputTab::Query),
                    onclick: move |_| active_tab.set(OutputTab::Query),
                    "Query"
                }
                button {
                    r#type: "button",
                    style: tab_style(active_tab() == OutputTab::Output),
                    onclick: move |_| active_tab.set(OutputTab::Output),
                    "Output"
                }
                if show_ai_chat {
                    button {
                        r#type: "button",
                        style: tab_style(active_tab() == OutputTab::AiChat),
                        onclick: move |_| active_tab.set(OutputTab::AiChat),
                        "AI Chat"
                    }
                }
            }
            div {
                class: "output-scroll",
                style: "flex: 1 1 auto; min-height: 0; overflow: auto; padding: 1rem;",
                {match active_tab() {
                    OutputTab::Query => rsx! {
                        pre {
                            class: "text-sm text-foreground",
                            style: "white-space: pre-wrap; overflow-wrap: anywhere;",
                            if query.is_empty() { "No query submitted yet." } else { "{query}" }
                        }
                    },
                    OutputTab::Output => render_query_output(output),
                    OutputTab::AiChat => rsx! {
                        p {
                            class: "text-sm text-foreground/60",
                            "AI chat is not implemented yet."
                        }
                    },
                }}
            }
        }
    }
}
