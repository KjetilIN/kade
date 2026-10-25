//! A table on the diagram: its name, row estimate and columns, with key
//! badges, note markers and the relation columns of the focus lit up.

use std::collections::{HashMap, HashSet};

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;

use super::model::Emphasis;
use super::note_indicator::NoteIndicator;
use super::selection_menu::ContextMenu;
use super::viewport::{client_point, Drag};
use crate::components::format::format_row_estimate;
use crate::db::schema::{display_table_name, ColumnInfo, TableInfo};
use crate::state::diagram::{
    card_height, Point, CARD_PADDING, CARD_WIDTH, HEADER_HEIGHT, ROW_HEIGHT,
};

/// The diagram state a card changes when it's pressed, hovered or
/// right-clicked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CardHandles {
    pub drag: Signal<Option<Drag>>,
    pub selection: Signal<Vec<String>>,
    pub menu: Signal<Option<ContextMenu>>,
    pub hovered: Signal<Option<String>>,
    /// The table the notes panel shows.
    pub notes_for: Signal<Option<String>>,
    /// Whether the notes panel should focus its composer.
    pub compose: Signal<bool>,
}

#[component]
pub fn TableCard(
    table_key: String,
    schema_name: String,
    table: TableInfo,
    position: Point,
    emphasis: Emphasis,
    dimmed: bool,
    is_selected: bool,
    on_path: bool,
    show_schema_prefix: bool,
    /// Key columns of the lines touching the focus.
    lit_columns: HashSet<String>,
    /// Each column's first note.
    column_notes: HashMap<String, String>,
    note_count: usize,
    handles: CardHandles,
) -> Element {
    let CardHandles {
        mut drag,
        mut selection,
        mut menu,
        mut hovered,
        mut notes_for,
        mut compose,
    } = handles;
    let opacity = if dimmed { "opacity-35" } else { "" };
    let height = card_height(table.columns.len());
    let (card_key, enter_key, menu_key, notes_key) = (
        table_key.clone(),
        table_key.clone(),
        table_key.clone(),
        table_key.clone(),
    );
    let rows = table.approx_row_count.map(format_row_estimate);

    rsx! {
        div {
            "data-table": "{table_key}",
            "data-selected": is_selected,
            "data-path": on_path,
            class: "group/card absolute rounded-[6px] border bg-surface transition-[opacity,border-color] {emphasis.card_class()} {opacity}",
            style: "left: {position.x}px; top: {position.y}px; width: {CARD_WIDTH}px; height: {height}px;",
            onmousedown: move |event| {
                event.stop_propagation();
                if event.trigger_button() == Some(MouseButton::Primary) {
                    drag.set(
                        Some(Drag::Card {
                            key: card_key.clone(),
                            start: client_point(event.client_coordinates()),
                            origin: position,
                            moved: false,
                            shift: event.modifiers().shift(),
                        }),
                    );
                }
            },
            oncontextmenu: move |event| {
                event.prevent_default();
                event.stop_propagation();
                if !selection.peek().contains(&menu_key) {
                    selection.set(vec![menu_key.clone()]);
                }
                let at = client_point(event.client_coordinates());
                menu.set(
                    Some(ContextMenu {
                        x: at.x,
                        y: at.y,
                        tables: selection(),
                    }),
                );
            },
            onmouseenter: move |_| {
                if drag().is_none() {
                    hovered.set(Some(enter_key.clone()));
                }
            },
            onmouseleave: move |_| hovered.set(None),
            div {
                class: "flex cursor-grab items-center gap-2 border-b border-border px-3",
                style: "height: {HEADER_HEIGHT}px;",
                span { class: "min-w-0 truncate font-mono text-xs font-medium text-fg",
                    if show_schema_prefix {
                        span { class: "text-fg-faint", "{schema_name}." }
                    }
                    "{table.name}"
                }
                if let Some(rows) = rows {
                    span { class: "ml-auto flex-none text-[10px] text-fg-faint", "{rows}" }
                }
            }
            div { style: "padding-bottom: {CARD_PADDING}px;",
                for column in table.columns.iter() {
                    ColumnRow {
                        key: "{column.name}",
                        column: column.clone(),
                        is_fk: table.is_foreign_key_column(&column.name),
                        lit: lit_columns.contains(&column.name),
                        note: column_notes.get(&column.name).cloned(),
                    }
                }
            }
            NoteIndicator {
                table: display_table_name(&table_key).to_string(),
                count: note_count,
                on_open: move |first: bool| {
                    notes_for.set(Some(notes_key.clone()));
                    compose.set(first);
                },
            }
        }
    }
}

/// The PK/FK badge in front of a column.
#[component]
pub fn KeyBadge(primary: bool, foreign: bool) -> Element {
    rsx! {
        span { class: "w-5 flex-none text-[9px] font-medium uppercase tracking-wide text-accent",
            if primary {
                "PK"
            } else if foreign {
                span { class: "text-steel", "FK" }
            }
        }
    }
}

/// The class of a column's name: accent when a lit line ends at it.
pub const fn column_name_class(lit: bool) -> &'static str {
    if lit {
        "min-w-0 truncate text-accent"
    } else {
        "min-w-0 truncate text-fg"
    }
}

#[component]
fn ColumnRow(column: ColumnInfo, is_fk: bool, lit: bool, note: Option<String>) -> Element {
    rsx! {
        div {
            "data-column": "{column.name}",
            class: "flex items-center gap-2 px-3 font-mono text-[11px]",
            style: "height: {ROW_HEIGHT}px;",
            KeyBadge { primary: column.is_primary_key, foreign: is_fk }
            span { class: "{column_name_class(lit)}", "{column.name}" }
            if let Some(text) = note {
                span {
                    class: "column-note flex-none text-accent",
                    title: "{text}",
                    "•"
                }
            }
            span { class: "ml-auto min-w-0 truncate text-fg-faint", "{column.data_type}" }
        }
    }
}
