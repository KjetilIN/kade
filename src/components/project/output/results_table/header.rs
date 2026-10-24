//! The header row: click to sort, drag to reorder, drag the right edge to
//! resize.

use dioxus::prelude::*;

use super::window::ROW_HEIGHT_PX;
use super::{ColumnResize, TableControls, MIN_COLUMN_WIDTH};
use crate::db::result::{next_sort, reorder_columns, SortDirection, TableSort};

pub fn render_table_header(
    columns: &[String],
    active_sort: Option<TableSort>,
    order: Vec<usize>,
    widths: &[Option<f64>],
    controls: &TableControls,
) -> Element {
    let controls = *controls;
    let TableControls {
        mut sort,
        column_widths,
        mut dragged_column,
        mut resize,
        ..
    } = controls;
    rsx! {
        thead {
            tr { style: "height: {ROW_HEIGHT_PX}px;",
                for (index, column, width) in order.into_iter().map(|index| (index, columns[index].clone(), widths[index])) {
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
                                span { aria_hidden: "true",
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
                                ondrop: move |_| drop_column(&controls, index, false),
                            }
                            div {
                                class: "absolute inset-y-0 right-0 z-10 w-1/2",
                                ondragover: move |event| event.prevent_default(),
                                ondrop: move |_| drop_column(&controls, index, true),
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
                                resize
                                    .set(
                                        Some(ColumnResize {
                                            column: index,
                                            start_x: event.data().coordinates().client().x,
                                            start_width: current_width,
                                        }),
                                    );
                            },
                        }
                    }
                }
            }
        }
    }
}

/// Drops the dragged column on the left (`after == false`) or right half of
/// column `target`.
fn drop_column(controls: &TableControls, target: usize, after: bool) {
    let TableControls {
        mut column_order,
        mut dragged_column,
        ..
    } = *controls;
    if let Some(source) = dragged_column() {
        column_order.set(reorder_columns(column_order(), source, target, after));
    }
    dragged_column.set(None);
}
