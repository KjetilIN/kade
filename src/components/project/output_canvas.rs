use crate::components::{HexagonMark, IconGrid};
use dioxus::prelude::*;
use sqlx::{Column, Row};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputView {
    Query,
    Agent,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QueryOutput {
    Message(String),
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<TableCell>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    display: String,
    sort_value: SortValue,
}

impl TableCell {
    fn text(value: impl Into<String>) -> Self {
        let display = value.into();
        Self {
            sort_value: SortValue::Text(display.clone()),
            display,
        }
    }

    fn boolean(value: bool) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Boolean(value),
        }
    }

    fn integer(value: i64) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Integer(value),
        }
    }

    fn float(value: f64) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Float(value),
        }
    }

    fn null() -> Self {
        Self {
            display: "NULL".to_string(),
            sort_value: SortValue::Null,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum SortValue {
    Null,
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortDirection {
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TableSort {
    column: usize,
    direction: SortDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryStats {
    pub row_count: usize,
    pub elapsed_ms: u128,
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

fn format_row_value(row: &sqlx::postgres::PgRow, index: usize) -> TableCell {
    if let Ok(value) = row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<chrono::NaiveDateTime>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<String>, _>(index) {
        return format_optional_text(value);
    }
    if let Ok(value) = row.try_get::<Option<bool>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::boolean);
    }
    if let Ok(value) = row.try_get::<Option<i16>, _>(index) {
        return value.map_or_else(TableCell::null, |value| {
            TableCell::integer(i64::from(value))
        });
    }
    if let Ok(value) = row.try_get::<Option<i32>, _>(index) {
        return value.map_or_else(TableCell::null, |value| {
            TableCell::integer(i64::from(value))
        });
    }
    if let Ok(value) = row.try_get::<Option<i64>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::integer);
    }
    if let Ok(value) = row.try_get::<Option<f32>, _>(index) {
        return value.map_or_else(TableCell::null, |value| TableCell::float(f64::from(value)));
    }
    if let Ok(value) = row.try_get::<Option<f64>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::float);
    }
    if let Ok(value) = row.try_get::<Option<Vec<u8>>, _>(index) {
        return value.map_or_else(TableCell::null, |value| {
            TableCell::text(format!("{value:?}"))
        });
    }

    TableCell::text("<unsupported value>")
}

fn format_optional<T: std::fmt::Display>(value: Option<T>) -> TableCell {
    value.map_or_else(TableCell::null, |value| TableCell::text(value.to_string()))
}

fn format_optional_text(value: Option<String>) -> TableCell {
    value.map_or_else(TableCell::null, TableCell::text)
}

const fn next_sort(current: Option<TableSort>, column: usize) -> Option<TableSort> {
    match current {
        Some(TableSort {
            column: active_column,
            direction: SortDirection::Ascending,
        }) if active_column == column => Some(TableSort {
            column,
            direction: SortDirection::Descending,
        }),
        Some(TableSort {
            column: active_column,
            direction: SortDirection::Descending,
        }) if active_column == column => None,
        _ => Some(TableSort {
            column,
            direction: SortDirection::Ascending,
        }),
    }
}

fn sort_rows(mut rows: Vec<Vec<TableCell>>, sort: Option<TableSort>) -> Vec<Vec<TableCell>> {
    let Some(sort) = sort else {
        return rows;
    };

    rows.sort_by(|left, right| {
        let left = left.get(sort.column).map(|cell| &cell.sort_value);
        let right = right.get(sort.column).map(|cell| &cell.sort_value);
        let ordering = compare_sort_values(left, right);
        let has_null = matches!(left, Some(SortValue::Null) | None)
            || matches!(right, Some(SortValue::Null) | None);
        if sort.direction == SortDirection::Descending && !has_null {
            ordering.reverse()
        } else {
            ordering
        }
    });
    rows
}

fn compare_sort_values(left: Option<&SortValue>, right: Option<&SortValue>) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    match (left, right) {
        (Some(SortValue::Null) | None, Some(SortValue::Null) | None) => Ordering::Equal,
        (Some(SortValue::Null) | None, _) => Ordering::Greater,
        (_, Some(SortValue::Null) | None) => Ordering::Less,
        (Some(SortValue::Integer(left)), Some(SortValue::Integer(right))) => left.cmp(right),
        (Some(SortValue::Float(left)), Some(SortValue::Float(right))) => left.total_cmp(right),
        (Some(SortValue::Boolean(left)), Some(SortValue::Boolean(right))) => left.cmp(right),
        (Some(SortValue::Text(left)), Some(SortValue::Text(right))) => left.cmp(right),
        (Some(left), Some(right)) => sort_value_label(left).cmp(sort_value_label(right)),
    }
}

const fn sort_value_label(value: &SortValue) -> &str {
    match value {
        SortValue::Null => "",
        SortValue::Integer(_) | SortValue::Float(_) => "number",
        SortValue::Boolean(_) => "boolean",
        SortValue::Text(_) => "text",
    }
}

const fn tab_class(active: bool) -> &'static str {
    if active {
        "flex items-center gap-1.5 rounded-[6px] bg-surface px-3 py-1.5 text-xs font-medium text-fg"
    } else {
        "flex items-center gap-1.5 rounded-[6px] px-3 py-1.5 text-xs text-fg-muted transition hover:text-fg"
    }
}

fn render_query_output(output: QueryOutput, mut sort: Signal<Option<TableSort>>) -> Element {
    match output {
        QueryOutput::Message(message) => rsx! {
            pre {
                class: "text-sm text-fg",
                style: "white-space: pre-wrap; overflow-wrap: anywhere;",
                "{message}"
            }
        },
        QueryOutput::Table { columns, rows } => {
            let active_sort = sort();
            let rows = sort_rows(rows, active_sort);
            rsx! {
            table {
                class: "w-full min-w-max border-collapse text-left",
                thead {
                    tr {
                        for (index, column) in columns.into_iter().enumerate() {
                            th {
                                class: "border-b border-border bg-surface px-3 py-2 text-xs font-semibold whitespace-nowrap text-fg",
                                button {
                                    r#type: "button",
                                    class: "inline-flex items-center gap-1 hover:text-accent",
                                    aria_label: "Sort by {column}",
                                    onclick: move |_| sort.set(next_sort(sort(), index)),
                                    "{column}"
                                    if active_sort.map(|active| active.column) == Some(index) {
                                        span {
                                            aria_hidden: "true",
                                            if active_sort.map(|active| active.direction) == Some(SortDirection::Ascending) {
                                                "↑"
                                            } else {
                                                "↓"
                                            }
                                        }
                                    }
                                }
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
                                    "{value.display}"
                                }
                            }
                        }
                    }
                }
            }
            }
        }
    }
}

#[component]
pub fn OutputCanvas(query: String, output: QueryOutput, stats: Option<QueryStats>) -> Element {
    let mut active_view = use_signal(|| OutputView::Query);
    let sort = use_signal(|| None::<TableSort>);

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
                        {render_query_output(output, sort)}
                        if let Some(stats) = stats {
                            p { class: "text-xs text-fg-faint", "{stats.row_count} rows · {stats.elapsed_ms}ms" }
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
        assert_eq!(format_optional::<i32>(None).display, "NULL");
        assert_eq!(format_optional::<String>(None).display, "NULL");
    }

    #[test]
    fn format_optional_formats_some_values() {
        assert_eq!(format_optional(Some(42_i64)).display, "42");
        assert_eq!(format_optional(Some(1.5_f64)).display, "1.5");
        assert_eq!(format_optional(Some(true)).display, "true");
        assert_eq!(format_optional(Some("text".to_string())).display, "text");
    }

    #[test]
    fn format_optional_keeps_empty_string_distinct_from_null() {
        assert_eq!(format_optional(Some(String::new())).display, "");
    }

    #[test]
    fn sort_rows_orders_numbers_and_keeps_null_last() {
        let rows = vec![
            vec![TableCell::integer(10)],
            vec![TableCell::null()],
            vec![TableCell::integer(2)],
        ];
        let ascending = sort_rows(
            rows.clone(),
            Some(TableSort {
                column: 0,
                direction: SortDirection::Ascending,
            }),
        );
        let descending = sort_rows(
            rows,
            Some(TableSort {
                column: 0,
                direction: SortDirection::Descending,
            }),
        );

        assert_eq!(
            ascending
                .iter()
                .map(|row| row[0].display.as_str())
                .collect::<Vec<_>>(),
            vec!["2", "10", "NULL"]
        );
        assert_eq!(
            descending
                .iter()
                .map(|row| row[0].display.as_str())
                .collect::<Vec<_>>(),
            vec!["10", "2", "NULL"]
        );
    }

    #[test]
    fn sort_rows_orders_booleans_and_text() {
        let booleans = sort_rows(
            vec![
                vec![TableCell::boolean(true)],
                vec![TableCell::boolean(false)],
            ],
            Some(TableSort {
                column: 0,
                direction: SortDirection::Ascending,
            }),
        );
        let text = sort_rows(
            vec![
                vec![TableCell::text("zebra")],
                vec![TableCell::text("apple")],
            ],
            Some(TableSort {
                column: 0,
                direction: SortDirection::Ascending,
            }),
        );

        assert_eq!(booleans[0][0].display, "false");
        assert_eq!(text[0][0].display, "apple");
    }

    #[test]
    fn next_sort_cycles_through_ascending_descending_and_off() {
        let ascending = next_sort(None, 1);
        let descending = next_sort(ascending, 1);

        assert_eq!(
            ascending,
            Some(TableSort {
                column: 1,
                direction: SortDirection::Ascending,
            })
        );
        assert_eq!(
            descending,
            Some(TableSort {
                column: 1,
                direction: SortDirection::Descending,
            })
        );
        assert_eq!(next_sort(descending, 1), None);
    }
}
