use crate::agent::message::{NoticeAction, ToolCallId};
use crate::agent::transcript::{ChatItem, TurnState};
use crate::components::project::error_display::QueryErrorDisplay;
use crate::components::project::{AgentTranscript, SchemaDiagram};
use crate::components::{
    use_toast, HexagonMark, IconDiagram, IconDownload, IconGrid, Spinner, ToastState,
};
use crate::db::query_error::ClassifiedQueryError;
use crate::db::schema::SchemaSnapshot;
use crate::state::HotkeyBindings;
use crate::views::diagram_session::use_diagram;
use dioxus::prelude::*;
use sqlx::{Column, Row};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::rc::Rc;

/// Which tab of the output canvas is showing. Owned by the project page, so
/// sending an agent message can switch to the Agent tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputView {
    Query,
    Agent,
    Diagram,
}

const fn page_count(row_count: usize) -> usize {
    row_count.div_ceil(RESULT_PAGE_SIZE)
}

fn page_window(row_count: usize, page: usize) -> (usize, usize) {
    let start = page.saturating_mul(RESULT_PAGE_SIZE).min(row_count);
    let end = start.saturating_add(RESULT_PAGE_SIZE).min(row_count);
    (start, end)
}

fn virtual_window(row_count: usize, scroll_offset: f64) -> (usize, usize) {
    if row_count <= VIRTUAL_WINDOW_ROWS {
        return (0, row_count);
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let first_visible = (scroll_offset.max(0.0) / f64::from(RESULT_ROW_HEIGHT)).floor() as usize;
    let start = first_visible
        .saturating_sub(VIRTUAL_OVERSCAN_ROWS)
        .min(row_count.saturating_sub(VIRTUAL_WINDOW_ROWS));
    let end = start.saturating_add(VIRTUAL_WINDOW_ROWS).min(row_count);
    (start, end)
}

fn is_truncated(value: &str) -> bool {
    value.chars().count() > INLINE_CELL_CHARACTER_LIMIT
}

fn truncate_cell_value(value: &str) -> String {
    if !is_truncated(value) {
        return value.to_string();
    }

    format!(
        "{}...",
        value
            .chars()
            .take(INLINE_CELL_CHARACTER_LIMIT)
            .collect::<String>()
    )
}

fn format_detail_value(value: &str) -> String {
    serde_json::from_str::<serde_json::Value>(value).map_or_else(
        |_| value.to_string(),
        |json| serde_json::to_string_pretty(&json).unwrap_or_else(|_| value.to_string()),
    )
}

#[derive(Clone, PartialEq)]
struct CellContextMenu {
    x: f64,
    y: f64,
    cell_text: String,
    row_text: String,
    table_text: Rc<String>,
}

fn format_copy_cell(cell: &TableCell) -> String {
    cell.display.clone()
}

fn format_copy_row(row: &[TableCell]) -> String {
    row.iter()
        .map(format_copy_cell)
        .collect::<Vec<_>>()
        .join("\t")
}

fn format_copy_table(columns: &[String], rows: &[Vec<TableCell>]) -> String {
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(columns.join("\t"));
    lines.extend(rows.iter().map(|row| format_copy_row(row)));
    lines.join("\n")
}

fn format_csv_field(value: &str) -> String {
    if value
        .chars()
        .any(|character| matches!(character, ',' | '"' | '\r' | '\n'))
    {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn format_csv(columns: &[String], rows: &[Vec<TableCell>]) -> String {
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(
        columns
            .iter()
            .map(|column| format_csv_field(column))
            .collect::<Vec<_>>()
            .join(","),
    );
    lines.extend(rows.iter().map(|row| {
        row.iter()
            .map(|cell| format_csv_field(&cell.display))
            .collect::<Vec<_>>()
            .join(",")
    }));
    lines.join("\r\n")
}

fn format_json(columns: &[String], rows: &[Vec<TableCell>]) -> Result<String, serde_json::Error> {
    let objects = rows
        .iter()
        .map(|row| {
            let mut object = serde_json::Map::new();
            for (column, cell) in columns.iter().zip(row) {
                object.insert(column.clone(), cell.to_json_value());
            }
            object
        })
        .collect::<Vec<_>>();
    serde_json::to_string_pretty(&objects)
}

fn export_csv(csv: String, mut toast: ToastState) {
    spawn(async move {
        let Some(file) = rfd::AsyncFileDialog::new()
            .set_title("Export query results")
            .set_file_name("query-results.csv")
            .add_filter("CSV", &["csv"])
            .save_file()
            .await
        else {
            return;
        };

        if let Err(error) = file.write(csv.as_bytes()).await {
            toast.error(format!("Could not export CSV: {error}"));
        }
    });
}

fn export_json(json: Result<String, String>, mut toast: ToastState) {
    let json = match json {
        Ok(json) => json,
        Err(error) => {
            toast.error(format!("Could not serialize JSON: {error}"));
            return;
        }
    };
    spawn(async move {
        let Some(file) = rfd::AsyncFileDialog::new()
            .set_title("Export query results")
            .set_file_name("query-results.json")
            .add_filter("JSON", &["json"])
            .save_file()
            .await
        else {
            return;
        };

        if let Err(error) = file.write(json.as_bytes()).await {
            toast.error(format!("Could not export JSON: {error}"));
        }
    });
}

pub(super) fn copy_to_clipboard(text: String, mut toast: ToastState) {
    spawn(async move {
        if let Err(error) = write_clipboard(text).await {
            toast.error(format!("Could not copy to clipboard: {error}"));
        }
    });
}

// The renderer's evaluator is a webview-local handle and must stay on Dioxus' local task.
#[allow(clippy::future_not_send)]
async fn write_clipboard(text: String) -> Result<(), String> {
    let serialized = match serde_json::to_string(&text) {
        Ok(serialized) => serialized,
        Err(error) => return Err(error.to_string()),
    };
    let script = format!(
        r#"
            const text = {serialized};
            try {{
                if (navigator.clipboard?.writeText) {{
                    await navigator.clipboard.writeText(text);
                    return "";
                }}
            }} catch (_) {{}}
            try {{
                const textarea = document.createElement("textarea");
                textarea.value = text;
                textarea.style.position = "fixed";
                textarea.style.opacity = "0";
                document.body.appendChild(textarea);
                textarea.focus();
                textarea.select();
                const copied = document.execCommand("copy");
                textarea.remove();
                return copied ? "" : "Clipboard access was denied";
            }} catch (error) {{
                return String(error);
            }}
        "#
    );
    match document::eval(&script).join::<String>().await {
        Ok(error) if error.is_empty() => Ok(()),
        Ok(error) => Err(error),
        Err(error) => Err(error.to_string()),
    }
}

fn render_table_cell(
    value: TableCell,
    width: Option<f64>,
    mut selected_cell: Signal<Option<String>>,
    mut context_menu: Signal<Option<CellContextMenu>>,
    row_text: String,
    table_text: Rc<String>,
) -> Element {
    let display = value.display;
    let detail_text = display.clone();
    let truncated = is_truncated(&display);
    let inline_value = truncate_cell_value(&display);

    rsx! {
        td {
            style: width.map(|width| format!("width: {width}px;")),
            class: "border-b border-border/50 px-3 py-2 text-sm whitespace-nowrap text-fg",
            oncontextmenu: move |event| {
                event.prevent_default();
                let pointer = event.data().coordinates().client();
                context_menu.set(Some(CellContextMenu {
                    x: pointer.x,
                    y: pointer.y,
                    cell_text: display.clone(),
                    row_text: row_text.clone(),
                    table_text: table_text.clone(),
                }));
            },
            if truncated {
                button {
                    r#type: "button",
                    class: "max-w-[40rem] truncate text-left hover:text-accent",
                    aria_label: "View full cell value",
                    onclick: move |_| selected_cell.set(Some(detail_text.clone())),
                    "{inline_value}"
                }
            } else {
                "{inline_value}"
            }
        }
    }
}

fn render_cell_detail(mut selected_cell: Signal<Option<String>>) -> Element {
    let Some(value) = selected_cell() else {
        return rsx! {};
    };
    let detail = format_detail_value(&value);

    rsx! {
        div {
            class: "fixed inset-0 z-50 flex items-center justify-center bg-backdrop/72 p-4",
            onclick: move |_| selected_cell.set(None),
            div {
                class: "flex max-h-[90vh] w-[48rem] max-w-full flex-col gap-4 rounded-[12px] border border-border bg-surface p-5",
                onclick: move |event| event.stop_propagation(),
                div {
                    class: "flex items-center justify-between",
                    h2 { class: "text-base font-semibold text-fg", "Cell value" }
                    button {
                        r#type: "button",
                        class: "rounded-[6px] border border-border px-3 py-1.5 text-sm text-fg hover:bg-bg",
                        aria_label: "Close cell value",
                        onclick: move |_| selected_cell.set(None),
                        "Close"
                    }

                }
                pre {
                    class: "min-h-0 overflow-auto whitespace-pre-wrap break-words rounded-[6px] bg-bg p-3 font-mono text-xs text-fg",
                    "{detail}"
                }
            }

        }
    }
}

fn render_context_menu(
    mut context_menu: Signal<Option<CellContextMenu>>,
    toast: ToastState,
) -> Element {
    let Some(menu) = context_menu() else {
        return rsx! {};
    };
    let cell_text = menu.cell_text;
    let row_text = menu.row_text;
    let table_text = menu.table_text;
    let x = menu.x;
    let y = menu.y;

    rsx! {
        div {
            class: "fixed z-50 flex min-w-40 flex-col rounded-[6px] border border-border bg-surface p-1 shadow-xl",
            style: "left: {x}px; top: {y}px;",
            oncontextmenu: move |event| event.prevent_default(),
            button {
                r#type: "button",
                class: "rounded px-3 py-2 text-left text-xs text-fg hover:bg-bg",
                aria_label: "Copy cell",
                onclick: move |_| {
                    context_menu.set(None);
                    copy_to_clipboard(cell_text.clone(), toast);
                },
                "Copy cell"
            }
            button {
                r#type: "button",
                class: "rounded px-3 py-2 text-left text-xs text-fg hover:bg-bg",
                aria_label: "Copy row",
                onclick: move |_| {
                    context_menu.set(None);
                    copy_to_clipboard(row_text.clone(), toast);
                },
                "Copy row"
            }
            button {
                r#type: "button",
                class: "rounded px-3 py-2 text-left text-xs text-fg hover:bg-bg",
                aria_label: "Copy table",
                onclick: move |_| {
                    context_menu.set(None);
                    copy_to_clipboard((*table_text).clone(), toast);
                },
                "Copy table"
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum QueryOutput {
    Message(String),
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<TableCell>>,
    },
    Error(ClassifiedQueryError),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    display: String,
    sort_value: SortValue,
    json_value: Option<serde_json::Value>,
}

impl TableCell {
    fn text(value: impl Into<String>) -> Self {
        let display = value.into();
        Self {
            sort_value: SortValue::Text(display.clone()),
            display,
            json_value: None,
        }
    }

    fn json(value: serde_json::Value) -> Self {
        let display = value.to_string();
        Self {
            sort_value: SortValue::Text(display.clone()),
            display,
            json_value: Some(value),
        }
    }

    fn boolean(value: bool) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Boolean(value),
            json_value: None,
        }
    }

    fn integer(value: i64) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Integer(value),
            json_value: None,
        }
    }

    fn float(value: f64) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Float(value),
            json_value: None,
        }
    }

    fn null() -> Self {
        Self {
            display: "NULL".to_string(),
            sort_value: SortValue::Null,
            json_value: None,
        }
    }

    /// The value as shown in the results table — also what the agent's
    /// query tool sends the model, so both see the same formatting.
    pub fn display(&self) -> &str {
        &self.display
    }

    fn to_json_value(&self) -> serde_json::Value {
        if let Some(value) = &self.json_value {
            return value.clone();
        }
        match &self.sort_value {
            SortValue::Null => serde_json::Value::Null,
            SortValue::Integer(value) => serde_json::Value::from(*value),
            SortValue::Float(value) => serde_json::Number::from_f64(*value).map_or_else(
                || serde_json::Value::String(self.display.clone()),
                serde_json::Value::Number,
            ),
            SortValue::Boolean(value) => serde_json::Value::from(*value),
            SortValue::Text(_) => serde_json::Value::String(self.display.clone()),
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

#[derive(Debug, Clone, Copy, PartialEq)]
struct ColumnResize {
    column: usize,
    start_x: f64,
    start_width: f64,
}

#[derive(Clone, Copy)]
struct TableControls {
    sort: Signal<Option<TableSort>>,
    column_order: Signal<Vec<usize>>,
    column_widths: Signal<Vec<Option<f64>>>,
    dragged_column: Signal<Option<usize>>,
    resize: Signal<Option<ColumnResize>>,
    selected_cell: Signal<Option<String>>,
    page: Signal<usize>,
    scroll_offset: Signal<f64>,
    context_menu: Signal<Option<CellContextMenu>>,
    export_menu_open: Signal<bool>,
}

#[derive(Clone, Copy)]
struct TableHeaderControls {
    sort: Signal<Option<TableSort>>,
    column_order: Signal<Vec<usize>>,
    column_widths: Signal<Vec<Option<f64>>>,
    dragged_column: Signal<Option<usize>>,
    resize: Signal<Option<ColumnResize>>,
}

#[derive(Clone, Copy)]
struct VirtualRowControls {
    column_order: Signal<Vec<usize>>,
    column_widths: Signal<Vec<Option<f64>>>,
    selected_cell: Signal<Option<String>>,
    context_menu: Signal<Option<CellContextMenu>>,
}

#[derive(Clone, Copy)]
struct PaginationControls {
    page: Signal<usize>,
    scroll_offset: Signal<f64>,
}

fn render_export_button(
    csv: String,
    json: Result<String, String>,
    toast: ToastState,
    mut menu_open: Signal<bool>,
) -> Element {
    rsx! {
        div {
            class: "relative flex flex-none",
            button {
                r#type: "button",
                class: "flex h-5 w-5 flex-none items-center justify-center border-none text-fg-faint transition hover:text-fg",
                aria_label: "Export results",
                aria_expanded: menu_open(),
                onclick: move |event| {
                    event.stop_propagation();
                    menu_open.set(!menu_open());
                },
                IconDownload { class: "h-3.5 w-3.5" }
            }
            if menu_open() {
                div {
                    class: "absolute right-0 top-full z-10 mt-1 flex min-w-36 flex-col rounded-[6px] border border-border bg-surface p-1 shadow-xl",
                    onclick: move |event| event.stop_propagation(),
                    button {
                        r#type: "button",
                        class: "rounded px-3 py-2 text-left text-xs text-fg hover:bg-bg",
                        aria_label: "Export results to CSV",
                        onclick: move |_| {
                            menu_open.set(false);
                            export_csv(csv.clone(), toast);
                        },
                        "Export CSV"
                    }
                    button {
                        r#type: "button",
                        class: "rounded px-3 py-2 text-left text-xs text-fg hover:bg-bg",
                        aria_label: "Export results to JSON",
                        onclick: move |_| {
                            menu_open.set(false);
                            export_json(json.clone(), toast);
                        },
                        "Export JSON"
                    }
                }
            }
        }
    }
}

const MIN_COLUMN_WIDTH: f64 = 96.0;
const INLINE_CELL_CHARACTER_LIMIT: usize = 160;
const RESULT_PAGE_SIZE: usize = 500;
const RESULT_ROW_HEIGHT: u8 = 40;
const VIRTUAL_WINDOW_ROWS: usize = 30;
const VIRTUAL_OVERSCAN_ROWS: usize = 5;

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

fn format_row_value(row: &sqlx::postgres::PgRow, index: usize) -> TableCell {
    if let Ok(value) = row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<chrono::NaiveDateTime>, _>(index) {
        return format_optional(value);
    }
    if let Ok(value) = row.try_get::<Option<serde_json::Value>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::json);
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

fn compare_sort_values(left: Option<&SortValue>, right: Option<&SortValue>) -> Ordering {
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

fn reorder_columns(
    mut order: Vec<usize>,
    source: usize,
    target: usize,
    insert_after: bool,
) -> Vec<usize> {
    let Some(source_position) = order.iter().position(|column| *column == source) else {
        return order;
    };
    if !order.contains(&target) {
        return order;
    }
    if source == target {
        return order;
    }

    order.remove(source_position);
    let target_position = order
        .iter()
        .position(|column| *column == target)
        .expect("target is retained when source and target differ");
    let insertion_index = target_position + usize::from(insert_after);
    order.insert(insertion_index, source);
    order
}

const fn sort_value_label(value: &SortValue) -> &str {
    match value {
        SortValue::Null => "",
        SortValue::Integer(_) | SortValue::Float(_) => "number",
        SortValue::Boolean(_) => "boolean",
        SortValue::Text(_) => "text",
    }
}

/// The marker on the Agent tab while the Query tab is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentTabMarker {
    Error,
    NeedsApproval,
    Running,
    Unread,
}

/// `unseen` is set when a turn ends while another tab is showing. The
/// turn states are exclusive, so at most one marker shows.
const fn agent_tab_marker(state: &TurnState, unseen: bool) -> Option<AgentTabMarker> {
    match state {
        TurnState::Running { .. } => Some(AgentTabMarker::Running),
        TurnState::AwaitingApproval => Some(AgentTabMarker::NeedsApproval),
        TurnState::Failed if unseen => Some(AgentTabMarker::Error),
        TurnState::Idle if unseen => Some(AgentTabMarker::Unread),
        TurnState::Failed | TurnState::Idle => None,
    }
}

fn render_agent_tab_marker(marker: Option<AgentTabMarker>) -> Element {
    match marker {
        Some(AgentTabMarker::Running) => rsx! {
            Spinner { class: "h-[11px] w-[11px]" }
        },
        Some(AgentTabMarker::NeedsApproval | AgentTabMarker::Unread) => rsx! {
            span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
        },
        Some(AgentTabMarker::Error) => rsx! {
            span { class: "h-1.5 w-1.5 rounded-full bg-error" }
        },
        None => rsx! {},
    }
}

const fn tab_class(active: bool) -> &'static str {
    if active {
        "flex items-center gap-1.5 rounded-[6px] bg-surface px-3 py-1.5 text-xs font-medium text-fg"
    } else {
        "flex items-center gap-1.5 rounded-[6px] px-3 py-1.5 text-xs text-fg-muted transition hover:text-fg"
    }
}

fn render_table_header(
    columns: &[String],
    active_sort: Option<TableSort>,
    order: Vec<usize>,
    widths: &[Option<f64>],
    controls: TableHeaderControls,
) -> Element {
    let mut sort = controls.sort;
    let mut column_order = controls.column_order;
    let column_widths = controls.column_widths;
    let mut dragged_column = controls.dragged_column;
    let mut resize = controls.resize;
    rsx! {
        thead {
            tr {
                style: "height: {RESULT_ROW_HEIGHT}px;",
                for (index, column, width) in order
                    .into_iter()
                    .map(|index| (index, columns[index].clone(), widths[index])) {
                    th {
                        class: "relative border-b border-border bg-surface px-3 py-2 text-xs font-semibold whitespace-nowrap text-fg",
                        style: width.map(|width| format!("width: {width}px;")),
                        draggable: true,
                        ondragstart: move |_| dragged_column.set(Some(index)),
                        ondragend: move |_| dragged_column.set(None),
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
                        if dragged_column().is_some_and(|source| source != index) {
                            div {
                                class: "absolute inset-y-0 left-0 z-10 w-1/2",
                                ondragover: move |event| event.prevent_default(),
                                ondrop: move |_| {
                                    if let Some(source) = dragged_column() {
                                        column_order.set(reorder_columns(
                                            column_order(),
                                            source,
                                            index,
                                            false,
                                        ));
                                    }
                                    dragged_column.set(None);
                                },
                            }
                            div {
                                class: "absolute inset-y-0 right-0 z-10 w-1/2",
                                ondragover: move |event| event.prevent_default(),
                                ondrop: move |_| {
                                    if let Some(source) = dragged_column() {
                                        column_order.set(reorder_columns(
                                            column_order(),
                                            source,
                                            index,
                                            true,
                                        ));
                                    }
                                    dragged_column.set(None);
                                },
                            }
                        }
                        div {
                            class: "absolute inset-y-0 right-0 z-20 w-1 cursor-col-resize",
                            aria_label: "Resize {column}",
                            onmousedown: move |event| {
                                let current_width = column_widths()
                                    .get(index)
                                    .and_then(|width| *width)
                                    .unwrap_or(MIN_COLUMN_WIDTH);
                                resize.set(Some(ColumnResize {
                                    column: index,
                                    start_x: event.data().coordinates().client().x,
                                    start_width: current_width,
                                }));
                            },
                        }
                    }
                }
            }
        }
    }
}

fn render_virtual_rows(
    columns: &[String],
    rows: &[Vec<TableCell>],
    copied_rows: &[String],
    page_bounds: (usize, usize),
    visible_range: (usize, usize),
    controls: VirtualRowControls,
) -> Element {
    let (page_start, page_end) = page_bounds;
    let page_row_count = page_end - page_start;
    let (visible_start, visible_end) = visible_range;
    let top_spacer_height = visible_start.saturating_mul(usize::from(RESULT_ROW_HEIGHT));
    let bottom_spacer_height =
        (page_row_count - visible_end).saturating_mul(usize::from(RESULT_ROW_HEIGHT));
    let table_text = Rc::new(format_copy_table(columns, rows));
    let first_visible_row = page_start + visible_start;
    let last_visible_row = page_start + visible_end;

    rsx! {
        tbody {
            if visible_start > 0 {
                tr {
                    aria_hidden: "true",
                    td {
                        colspan: columns.len(),
                        style: "height: {top_spacer_height}px; padding: 0; border: 0;",
                    }
                }
            }
            for row_index in first_visible_row..last_visible_row {
                tr {
                    style: "height: {RESULT_ROW_HEIGHT}px;",
                    for index in &(controls.column_order)() {
                        {render_table_cell(
                            rows[row_index][*index].clone(),
                            (controls.column_widths)()[*index],
                            controls.selected_cell,
                            controls.context_menu,
                            copied_rows[row_index].clone(),
                            table_text.clone(),
                        )}
                    }
                }
            }
            if visible_end < page_row_count {
                tr {
                    aria_hidden: "true",
                    td {
                        colspan: columns.len(),
                        style: "height: {bottom_spacer_height}px; padding: 0; border: 0;",
                    }
                }
            }
        }
    }
}

fn render_pagination(
    row_count: usize,
    start: usize,
    end: usize,
    page: usize,
    page_count: usize,
    controls: PaginationControls,
) -> Element {
    let mut previous_page = controls.page;
    let mut next_page = controls.page;
    let mut scroll_offset = controls.scroll_offset;

    rsx! {
        div {
            class: "flex items-center justify-between gap-3 pt-2 text-xs text-fg-muted",
            span { "Displaying {start + 1}-{end} of {row_count} rows" }
            if page_count > 1 {
                div {
                    class: "flex items-center gap-2",
                    button {
                        r#type: "button",
                        class: "rounded-[6px] border border-border px-2 py-1 hover:bg-bg disabled:cursor-not-allowed disabled:opacity-50",
                        disabled: page == 0,
                        aria_label: "Previous results page",
                        onclick: move |_| {
                            scroll_offset.set(0.0);
                            previous_page.set(page.saturating_sub(1));
                        },
                        "Previous"
                    }
                    span { "Page {page + 1} of {page_count}" }
                    button {
                        r#type: "button",
                        class: "rounded-[6px] border border-border px-2 py-1 hover:bg-bg disabled:cursor-not-allowed disabled:opacity-50",
                        disabled: page + 1 == page_count,
                        aria_label: "Next results page",
                        onclick: move |_| {
                            scroll_offset.set(0.0);
                            next_page.set(page + 1);
                        },
                        "Next"
                    }
                }
            }
        }
    }
}

// The `Table` arm's row-rendering setup accounts for most of this; splitting
// it out would just move the line count around rather than reduce it.
#[allow(clippy::too_many_lines)]
fn render_query_output(
    query: &str,
    output: QueryOutput,
    controls: &TableControls,
    toast: ToastState,
    on_rerun: EventHandler<String>,
) -> Element {
    let query_line = (!query.is_empty()).then(|| {
        rsx! {
            span { class: "truncate font-mono text-[10px] uppercase tracking-wide text-fg-faint", "LATEST QUERY · {query}" }
        }
    });
    match output {
        QueryOutput::Message(message) => rsx! {
            {query_line}
            pre {
                class: "text-sm text-fg",
                style: "white-space: pre-wrap; overflow-wrap: anywhere;",
                "{message}"
            }
        },
        QueryOutput::Error(error) => rsx! {
            {query_line}
            QueryErrorDisplay { error, on_rerun }
        },
        QueryOutput::Table { columns, rows } => {
            let active_sort = (controls.sort)();
            let rows = sort_rows(rows, active_sort);
            let csv = format_csv(&columns, &rows);
            let json = format_json(&columns, &rows).map_err(|error| error.to_string());
            let copied_rows = rows
                .iter()
                .map(|row| format_copy_row(row))
                .collect::<Vec<_>>();
            let row_count = rows.len();
            let page_count = page_count(row_count);
            let page = (controls.page)().min(page_count.saturating_sub(1));
            let (start, end) = page_window(row_count, page);
            let page_row_count = end - start;
            let (visible_start, visible_end) =
                virtual_window(page_row_count, (controls.scroll_offset)());
            let order = (controls.column_order)();
            let widths = (controls.column_widths)();
            let mut column_widths = controls.column_widths;
            let mut resize = controls.resize;
            let mut scroll_offset = controls.scroll_offset;
            rsx! {
                div {
                    class: "flex min-h-0 flex-1 flex-col gap-2",
                    div {
                        class: "flex items-center justify-between gap-2",
                        {query_line}
                        {render_export_button(csv, json, toast, controls.export_menu_open)}
                    }
                    div {
                        id: "result-rows-viewport",
                        key: "{page}",
                        class: "min-h-0 flex-1 overflow-auto",
                        onscroll: move |event| {
                            scroll_offset
                                .set(event.scroll_top() - f64::from(RESULT_ROW_HEIGHT));
                        },
                        table {
                            class: "w-full min-w-max border-collapse text-left",
                            onmousemove: move |event| {
                                let Some(resize_state) = resize() else {
                                    return;
                                };
                                let width = (resize_state.start_width
                                    + event.data().coordinates().client().x
                                    - resize_state.start_x)
                                    .max(MIN_COLUMN_WIDTH);
                                column_widths.with_mut(|widths| {
                                    widths[resize_state.column] = Some(width);
                                });
                            },
                            onmouseup: move |_| resize.set(None),
                            {render_table_header(
                                &columns,
                                active_sort,
                                order,
                                &widths,
                                TableHeaderControls {
                                    sort: controls.sort,
                                    column_order: controls.column_order,
                                    column_widths: controls.column_widths,
                                    dragged_column: controls.dragged_column,
                                    resize: controls.resize,
                                },
                            )}
                            {render_virtual_rows(
                                &columns,
                                &rows,
                                &copied_rows,
                                (start, end),
                                (visible_start, visible_end),
                                VirtualRowControls {
                                    column_order: controls.column_order,
                                    column_widths: controls.column_widths,
                                    selected_cell: controls.selected_cell,
                                    context_menu: controls.context_menu,
                                },
                            )}
                        }
                    }
                    {render_pagination(
                        row_count,
                        start,
                        end,
                        page,
                        page_count,
                        PaginationControls {
                            page: controls.page,
                            scroll_offset: controls.scroll_offset,
                        },
                    )}
                }
            }
        }
    }
}

#[component]
pub fn OutputCanvas(
    query: String,
    output: QueryOutput,
    stats: Option<QueryStats>,
    on_rerun: EventHandler<String>,
    mut active_view: Signal<OutputView>,
    agent_items: Vec<ChatItem>,
    agent_running: bool,
    agent_state: TurnState,
    /// A turn ended while another tab was showing.
    agent_unseen: bool,
    agent_open_runs: Signal<HashSet<String>>,
    /// Fold a finished turn's tool calls into one "N steps" line.
    agent_collapse_tool_calls: bool,
    agent_hotkeys: HotkeyBindings,
    on_agent_approve: EventHandler<(ToolCallId, bool)>,
    on_agent_notice_action: EventHandler<NoticeAction>,
    /// Shows the Agent tab and scrolls to the call waiting for approval.
    on_show_approval: EventHandler<()>,
    project_id: String,
    connected: bool,
    schema_loading: bool,
    schema: Option<SchemaSnapshot>,
) -> Element {
    let marker = if active_view() == OutputView::Agent {
        None
    } else {
        agent_tab_marker(&agent_state, agent_unseen)
    };
    let awaiting_approval = agent_state == TurnState::AwaitingApproval;
    let diagram = use_diagram();
    let open_schema = schema.clone();
    let column_count = match &output {
        QueryOutput::Message(_) | QueryOutput::Error(_) => 0,
        QueryOutput::Table { columns, .. } => columns.len(),
    };
    let mut sort = use_signal(|| None::<TableSort>);
    let mut column_order = use_signal(move || (0..column_count).collect::<Vec<_>>());
    let mut column_widths = use_signal(move || vec![None; column_count]);
    let dragged_column = use_signal(|| None::<usize>);
    let resize = use_signal(|| None::<ColumnResize>);
    let selected_cell = use_signal(|| None::<String>);
    let mut page = use_signal(|| 0_usize);
    let mut scroll_offset = use_signal(|| 0.0_f64);
    let mut context_menu = use_signal(|| None::<CellContextMenu>);
    let mut export_menu_open = use_signal(|| false);

    // `output`/`query` are plain props, not `Signal`s, so a `use_effect`
    // can't subscribe to them — reset inline instead, keyed off a shadow
    // signal of the last-seen `(query, column_count)`, whenever a new
    // result (or its column count) differs from the last one rendered.
    let mut last_result = use_signal(|| (query.clone(), column_count));
    if (&query, column_count) != (&last_result.read().0, last_result.read().1) {
        last_result.set((query.clone(), column_count));
        column_order.set((0..column_count).collect());
        column_widths.set(vec![None; column_count]);
        sort.set(None);
        page.set(0);
        scroll_offset.set(0.0);
    }
    let toast = use_toast();
    let table_controls = TableControls {
        sort,
        column_order,
        column_widths,
        dragged_column,
        resize,
        selected_cell,
        page,
        scroll_offset,
        context_menu,
        export_menu_open,
    };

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
                    {render_agent_tab_marker(marker)}
                }
                button {
                    r#type: "button",
                    class: tab_class(active_view() == OutputView::Diagram),
                    onclick: move |_| active_view.set(OutputView::Diagram),
                    IconDiagram { class: "h-3.5 w-3.5" }
                    "Diagram"
                }
            }
            if awaiting_approval {
                div {
                    id: "agent-approval-bar",
                    role: "status",
                    class: "flex flex-shrink-0 items-center gap-2 border-b border-accent-border bg-surface px-4 py-1.5 text-xs text-fg",
                    span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
                    span { class: "flex-1", "Agent is waiting for your approval" }
                    button {
                        r#type: "button",
                        class: "text-accent transition hover:underline",
                        onclick: move |_| on_show_approval.call(()),
                        "Show"
                    }
                }
            }
            if active_view() == OutputView::Diagram {
                SchemaDiagram {
                    project_id,
                    connected,
                    schema_loading,
                    schema,
                }
            } else {
                div {
                class: "output-scroll flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-4",
                onclick: move |_| {
                    context_menu.set(None);
                    export_menu_open.set(false);
                },
                {match active_view() {
                    OutputView::Query => rsx! {
                        {render_query_output(&query, output, &table_controls, toast, on_rerun)}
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
                        AgentTranscript {
                            items: agent_items,
                            running: agent_running,
                            open_runs: agent_open_runs,
                            collapse_tool_calls: agent_collapse_tool_calls,
                            hotkeys: agent_hotkeys,
                            on_approve: on_agent_approve,
                            on_notice_action: on_agent_notice_action,
                            on_open_tables: move |(tables, caption): (Vec<String>, String)| {
                                diagram.open_view(tables, caption, None, open_schema.as_ref());
                                active_view.set(OutputView::Diagram);
                            },
                        }
                    },
                    OutputView::Diagram => rsx! {},
                }}
                }
            }
        }
        {render_cell_detail(selected_cell)}
        {render_context_menu(context_menu, toast)}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_tab_marker_follows_the_turn() {
        let running = TurnState::Running {
            action: "Thinking…".into(),
        };
        assert_eq!(
            agent_tab_marker(&running, false),
            Some(AgentTabMarker::Running)
        );
        assert_eq!(
            agent_tab_marker(&TurnState::AwaitingApproval, false),
            Some(AgentTabMarker::NeedsApproval)
        );
        assert_eq!(
            agent_tab_marker(&TurnState::Failed, true),
            Some(AgentTabMarker::Error)
        );
        assert_eq!(
            agent_tab_marker(&TurnState::Idle, true),
            Some(AgentTabMarker::Unread)
        );
        assert_eq!(agent_tab_marker(&TurnState::Idle, false), None);
        assert_eq!(agent_tab_marker(&TurnState::Failed, false), None);
    }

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

    #[test]
    fn reorder_columns_moves_source_before_target() {
        assert_eq!(
            reorder_columns(vec![0, 1, 2, 3], 3, 1, false),
            vec![0, 3, 1, 2]
        );
    }

    #[test]
    fn reorder_columns_moves_source_after_target() {
        assert_eq!(
            reorder_columns(vec![0, 1, 2, 3], 0, 2, true),
            vec![1, 2, 0, 3]
        );
    }

    #[test]
    fn reorder_columns_ignores_unknown_or_identical_columns() {
        assert_eq!(reorder_columns(vec![0, 1, 2], 4, 1, false), vec![0, 1, 2]);
        assert_eq!(reorder_columns(vec![0, 1, 2], 1, 1, true), vec![0, 1, 2]);
    }

    #[test]
    fn long_values_are_truncated_at_the_inline_limit() {
        let value = "x".repeat(INLINE_CELL_CHARACTER_LIMIT + 1);

        assert!(is_truncated(&value));
        assert_eq!(
            truncate_cell_value(&value),
            format!("{}...", "x".repeat(INLINE_CELL_CHARACTER_LIMIT))
        );
    }

    #[test]
    fn json_detail_values_are_pretty_printed() {
        assert_eq!(
            format_detail_value(r#"{"name":"Kade","items":[1,2]}"#),
            "{\n  \"name\": \"Kade\",\n  \"items\": [\n    1,\n    2\n  ]\n}"
        );
    }

    #[test]
    fn copy_cell_and_row_preserve_displayed_null_formatting() {
        let row = vec![TableCell::text("value"), TableCell::null()];

        assert_eq!(format_copy_cell(&row[0]), "value");
        assert_eq!(format_copy_row(&row), "value\tNULL");
    }

    #[test]
    fn copy_table_includes_headers_and_every_row() {
        let columns = vec!["name".to_string(), "count".to_string()];
        let rows = vec![
            vec![TableCell::text("first"), TableCell::integer(1)],
            vec![TableCell::text("second"), TableCell::null()],
        ];

        assert_eq!(
            format_copy_table(&columns, &rows),
            "name\tcount\nfirst\t1\nsecond\tNULL"
        );
    }

    #[test]
    fn csv_export_quotes_special_fields_and_keeps_null_display() {
        let columns = vec![
            "name".to_string(),
            "special,header".to_string(),
            "note".to_string(),
            "optional".to_string(),
        ];
        let rows = vec![vec![
            TableCell::text("ordinary"),
            TableCell::text("comma,value"),
            TableCell::text("quote \"value\"\nand line"),
            TableCell::null(),
        ]];

        assert_eq!(
            format_csv(&columns, &rows),
            "name,\"special,header\",note,optional\r\nordinary,\"comma,value\",\"quote \"\"value\"\"\nand line\",NULL"
        );
    }

    #[test]
    fn json_export_preserves_native_types_and_duplicate_column_policy() {
        let columns = vec![
            "name".to_string(),
            "count".to_string(),
            "ratio".to_string(),
            "enabled".to_string(),
            "missing".to_string(),
            "payload".to_string(),
            "name".to_string(),
        ];
        let rows = vec![vec![
            TableCell::text("first"),
            TableCell::integer(42),
            TableCell::float(1.5),
            TableCell::boolean(true),
            TableCell::null(),
            TableCell::json(serde_json::json!({"items": [1, 2]})),
            TableCell::text("last"),
        ]];

        let json = format_json(&columns, &rows).expect("representative values serialize");
        let parsed: serde_json::Value =
            serde_json::from_str(&json).expect("serialized output is valid JSON");

        assert_eq!(
            parsed,
            serde_json::json!([{
                "name": "last",
                "count": 42,
                "ratio": 1.5,
                "enabled": true,
                "missing": null,
                "payload": {"items": [1, 2]}
            }])
        );
    }

    #[test]
    fn page_window_limits_rows_to_the_page_size() {
        assert_eq!(page_count(0), 0);
        assert_eq!(page_count(RESULT_PAGE_SIZE + 1), 2);
        assert_eq!(page_window(501, 0), (0, 500));
        assert_eq!(page_window(501, 1), (500, 501));
    }

    #[test]
    fn virtual_window_tracks_scroll_and_keeps_overscan_in_bounds() {
        assert_eq!(virtual_window(20, 0.0), (0, 20));
        assert_eq!(virtual_window(500, 0.0), (0, VIRTUAL_WINDOW_ROWS));
        assert_eq!(
            virtual_window(500, f64::from(RESULT_ROW_HEIGHT) * 10.0),
            (5, 35)
        );
        assert_eq!(virtual_window(500, f64::MAX), (470, 500));
    }
}
