//! The Query tab's results: a sortable, reorderable, resizable table with
//! pagination and virtual scrolling, or a message or a query error.

mod cell_detail;
mod context_menu;
mod export;
mod header;
mod pagination;
mod rows;
mod window;

use std::rc::Rc;

use dioxus::prelude::*;

use crate::components::project::error_display::QueryErrorDisplay;
use crate::contexts::toast::ToastState;
use crate::db::result::{sort_rows, QueryOutput, TableCell, TableSort};
use cell_detail::render_cell_detail;
use context_menu::{render_context_menu, CellContextMenu};
use export::render_export_button;
use header::render_table_header;
use pagination::render_pagination;
use rows::render_virtual_rows;
use window::{page_count, page_window, virtual_window, ROW_HEIGHT_PX};

/// Columns can't be resized narrower than this, in px.
const MIN_COLUMN_WIDTH: f64 = 96.0;

/// A table result with its rows in display (sorted) order, shared by the
/// body, the copy menu and export.
#[derive(Debug, PartialEq)]
pub struct ResultRows {
    columns: Vec<String>,
    rows: Vec<Vec<TableCell>>,
}

/// A column resize in progress, from the mouse-down on its edge.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ColumnResize {
    column: usize,
    start_x: f64,
    start_width: f64,
}

/// The table's view state. Reset whenever a new result arrives.
#[derive(Clone, Copy)]
pub struct TableControls {
    sort: Signal<Option<TableSort>>,
    /// Display position → column index.
    column_order: Signal<Vec<usize>>,
    /// Per column index; `None` until the user resizes it.
    column_widths: Signal<Vec<Option<f64>>>,
    dragged_column: Signal<Option<usize>>,
    resize: Signal<Option<ColumnResize>>,
    /// Full text of the cell whose detail modal is open.
    selected_cell: Signal<Option<String>>,
    page: Signal<usize>,
    /// How far the body is scrolled past the header row, in px.
    scroll_offset: Signal<f64>,
    context_menu: Signal<Option<CellContextMenu>>,
    export_menu_open: Signal<bool>,
}

impl TableControls {
    /// Closes the cell menu and the export menu (a click anywhere else).
    pub fn close_menus(mut self) {
        self.context_menu.set(None);
        self.export_menu_open.set(false);
    }
}

/// The table state for `output`, reset when `query` or the column count
/// changes.
pub fn use_table_controls(query: &str, output: &QueryOutput) -> TableControls {
    let column_count = output.column_count();
    let mut controls = TableControls {
        sort: use_signal(|| None),
        column_order: use_signal(move || (0..column_count).collect()),
        column_widths: use_signal(move || vec![None; column_count]),
        dragged_column: use_signal(|| None),
        resize: use_signal(|| None),
        selected_cell: use_signal(|| None),
        page: use_signal(|| 0),
        scroll_offset: use_signal(|| 0.0),
        context_menu: use_signal(|| None),
        export_menu_open: use_signal(|| false),
    };

    // `output`/`query` are plain props, not `Signal`s, so a `use_effect`
    // can't subscribe to them — reset inline instead, keyed off a shadow
    // signal of the last-seen `(query, column_count)`, whenever a new
    // result (or its column count) differs from the last one rendered.
    let mut last_result = use_signal(|| (query.to_string(), column_count));
    let changed = {
        let last = last_result.read();
        (query, column_count) != (last.0.as_str(), last.1)
    };
    if changed {
        last_result.set((query.to_string(), column_count));
        controls.column_order.set((0..column_count).collect());
        controls.column_widths.set(vec![None; column_count]);
        controls.sort.set(None);
        controls.page.set(0);
        controls.scroll_offset.set(0.0);
    }
    controls
}

/// The cell detail modal and the cell menu, rendered outside the
/// scrolling area so they aren't clipped.
pub fn render_table_overlays(controls: &TableControls, toast: ToastState) -> Element {
    rsx! {
        {render_cell_detail(controls.selected_cell)}
        {render_context_menu(controls.context_menu, toast)}
    }
}

pub fn render_query_output(
    query: &str,
    output: QueryOutput,
    controls: &TableControls,
    toast: ToastState,
    on_rerun: EventHandler<String>,
) -> Element {
    let query_line = (!query.is_empty()).then(|| {
        rsx! {
            span { class: "truncate font-mono text-[10px] uppercase tracking-wide text-fg-faint",
                "LATEST QUERY · {query}"
            }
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
            let result = Rc::new(ResultRows {
                rows: sort_rows(rows, active_sort),
                columns,
            });
            render_table(query_line, &result, active_sort, controls, toast)
        }
    }
}

/// The query line and export button, the scrolling table of the current
/// page, and the pagination line.
fn render_table(
    query_line: Option<Element>,
    result: &Rc<ResultRows>,
    active_sort: Option<TableSort>,
    controls: &TableControls,
    toast: ToastState,
) -> Element {
    let controls = *controls;
    let TableControls {
        mut column_widths,
        mut resize,
        mut scroll_offset,
        ..
    } = controls;
    let row_count = result.rows.len();
    let page_count = page_count(row_count);
    let page = (controls.page)().min(page_count.saturating_sub(1));
    let (start, end) = page_window(row_count, page);
    let visible = virtual_window(end - start, (controls.scroll_offset)());

    rsx! {
        div { class: "flex min-h-0 flex-1 flex-col gap-2",
            div { class: "flex items-center justify-between gap-2",
                {query_line}
                {render_export_button(result.clone(), toast, controls.export_menu_open)}
            }
            div {
                id: "result-rows-viewport",
                key: "{page}",
                class: "min-h-0 flex-1 overflow-auto",
                onscroll: move |event| {
                    // The header row scrolls with the body, so the first body
                    // row starts one row height down.
                    scroll_offset.set(event.scroll_top() - f64::from(ROW_HEIGHT_PX));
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
                        column_widths
                            .with_mut(|widths| {
                                widths[resize_state.column] = Some(width);
                            });
                    },
                    onmouseup: move |_| resize.set(None),
                    {
                        render_table_header(
                            &result.columns,
                            active_sort,
                            (controls.column_order)(),
                            &column_widths(),
                            &controls,
                        )
                    }
                    {render_virtual_rows(result, (start, end), visible, &controls)}
                }
            }
            {render_pagination(row_count, (start, end), page, page_count, &controls)}
        }
    }
}
