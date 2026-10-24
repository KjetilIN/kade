//! The table body. Only the rows near the scroll position are rendered;
//! spacer rows stand in for the rest so the scrollbar stays true.

use std::rc::Rc;

use dioxus::prelude::*;

use super::context_menu::CellContextMenu;
use super::window::{is_truncated, rows_height, truncate_cell_value, ROW_HEIGHT_PX};
use super::{ResultRows, TableControls};
use crate::db::result::TableCell;

/// Renders rows `visible_range` of the page `page_bounds` of `result`.
pub fn render_virtual_rows(
    result: &Rc<ResultRows>,
    page_bounds: (usize, usize),
    visible_range: (usize, usize),
    controls: &TableControls,
) -> Element {
    let (page_start, page_end) = page_bounds;
    let page_row_count = page_end - page_start;
    let (visible_start, visible_end) = visible_range;
    let top_spacer_height = rows_height(visible_start);
    let bottom_spacer_height = rows_height(page_row_count - visible_end);
    let column_span = result.columns.len();
    let order = (controls.column_order)();
    let widths = (controls.column_widths)();

    rsx! {
        tbody {
            if visible_start > 0 {
                tr { aria_hidden: "true",
                    td {
                        colspan: column_span,
                        style: "height: {top_spacer_height}px; padding: 0; border: 0;",
                    }
                }
            }
            for row_index in (page_start + visible_start)..(page_start + visible_end) {
                tr { style: "height: {ROW_HEIGHT_PX}px;",
                    for index in &order {
                        {
                            render_table_cell(
                                &result.rows[row_index][*index],
                                widths[*index],
                                controls,
                                result.clone(),
                                row_index,
                            )
                        }
                    }
                }
            }
            if visible_end < page_row_count {
                tr { aria_hidden: "true",
                    td {
                        colspan: column_span,
                        style: "height: {bottom_spacer_height}px; padding: 0; border: 0;",
                    }
                }
            }
        }
    }
}

/// One cell. Long values are cut short and open in full on click;
/// right-click opens the copy menu.
fn render_table_cell(
    cell: &TableCell,
    width: Option<f64>,
    controls: &TableControls,
    result: Rc<ResultRows>,
    row_index: usize,
) -> Element {
    let TableControls {
        mut selected_cell,
        mut context_menu,
        ..
    } = *controls;
    let display = cell.display().to_string();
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
                context_menu
                    .set(
                        Some(CellContextMenu {
                            x: pointer.x,
                            y: pointer.y,
                            cell_text: display.clone(),
                            result: result.clone(),
                            row_index,
                        }),
                    );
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
