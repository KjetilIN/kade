//! The right-click menu on a result cell: copy the cell, its row, or the
//! whole (sorted) table.

use std::rc::Rc;

use dioxus::prelude::*;

use super::ResultRows;
use crate::components::js::copy_to_clipboard;
use crate::contexts::toast::ToastState;
use crate::db::result::{format_copy_row, format_copy_table};

/// Where the menu opened and which cell it's for. The row and table text
/// are only built when picked, since most menus copy just the cell.
#[derive(Clone, PartialEq)]
pub struct CellContextMenu {
    pub x: f64,
    pub y: f64,
    pub cell_text: String,
    pub result: Rc<ResultRows>,
    pub row_index: usize,
}

impl CellContextMenu {
    fn row_text(&self) -> String {
        self.result
            .rows
            .get(self.row_index)
            .map(|row| format_copy_row(row))
            .unwrap_or_default()
    }

    fn table_text(&self) -> String {
        format_copy_table(&self.result.columns, &self.result.rows)
    }
}

const ITEM_CLASS: &str = "rounded px-3 py-2 text-left text-xs text-fg hover:bg-bg";

pub fn render_context_menu(
    mut context_menu: Signal<Option<CellContextMenu>>,
    toast: ToastState,
) -> Element {
    let Some(menu) = context_menu() else {
        return rsx! {};
    };
    let (x, y) = (menu.x, menu.y);
    let menu = Rc::new(menu);
    let mut copy = move |text: String| {
        context_menu.set(None);
        copy_to_clipboard(text, toast);
    };
    let (cell_menu, row_menu, table_menu) = (menu.clone(), menu.clone(), menu);

    rsx! {
        div {
            class: "fixed z-50 flex min-w-40 flex-col rounded-[6px] border border-border bg-surface p-1 shadow-xl",
            style: "left: {x}px; top: {y}px;",
            oncontextmenu: move |event| event.prevent_default(),
            button {
                r#type: "button",
                class: ITEM_CLASS,
                aria_label: "Copy cell",
                onclick: move |_| copy(cell_menu.cell_text.clone()),
                "Copy cell"
            }
            button {
                r#type: "button",
                class: ITEM_CLASS,
                aria_label: "Copy row",
                onclick: move |_| copy(row_menu.row_text()),
                "Copy row"
            }
            button {
                r#type: "button",
                class: ITEM_CLASS,
                aria_label: "Copy table",
                onclick: move |_| copy(table_menu.table_text()),
                "Copy table"
            }
        }
    }
}
