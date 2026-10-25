//! A small, read-only diagram of a few tables, drawn in the agent chat.

use std::collections::HashSet;

use dioxus::prelude::*;

use super::edge_line::EdgeStyle;
use super::model::{build_edges, edge_markers};
use super::table_card::{column_name_class, KeyBadge};
use crate::components::IconDiagram;
use crate::db::schema::{SchemaSnapshot, TableInfo};
use crate::state::diagram::{
    card_height, DiagramLayout, Point, CARD_PADDING, CARD_WIDTH, HEADER_HEIGHT, ROW_HEIGHT,
};

/// The tallest a diagram in the chat is drawn before it's scaled down.
const MINI_MAX_HEIGHT: f64 = 360.0;
const MINI_PADDING: f64 = 16.0;

/// A small, read-only diagram of a few tables, drawn in the agent chat by
/// `show_in_diagram` (#214). Scaled down to fit the chat's width; hovering
/// a table lights up its relations. `on_open` opens the same tables in the
/// Diagram tab.
#[component]
pub fn MiniDiagram(tables: SchemaSnapshot, caption: String, on_open: EventHandler<()>) -> Element {
    let mut width = use_signal(|| 0.0_f64);
    let mut hovered = use_signal(|| None::<String>);
    let layout = DiagramLayout::auto(&tables);
    let visible: Vec<(String, &str, &TableInfo)> = tables.keyed_tables().collect();
    let edges = build_edges(&visible, &layout);
    let count = visible.len();
    let Some((min, max)) = layout.bounds(&tables) else {
        return rsx! {};
    };
    let full_width = 2.0f64.mul_add(MINI_PADDING, max.x - min.x);
    let full_height = 2.0f64.mul_add(MINI_PADDING, max.y - min.y);
    let available = if width() > 0.0 { width() } else { full_width };
    let scale = (available / full_width)
        .min(MINI_MAX_HEIGHT / full_height)
        .min(1.0);
    let offset = Point {
        x: MINI_PADDING - min.x,
        y: MINI_PADDING - min.y,
    };
    let focus = hovered();
    let lit_columns: HashSet<(String, String)> = edges
        .iter()
        .filter(|e| focus.as_ref().is_some_and(|f| e.touches(f)))
        .flat_map(|e| {
            e.from_columns
                .iter()
                .map(|c| (e.from_key.clone(), c.clone()))
                .chain(e.to_columns.iter().map(|c| (e.to_key.clone(), c.clone())))
        })
        .collect();
    let show_schema_prefix = tables
        .schemas
        .iter()
        .filter(|s| !s.tables.is_empty())
        .count()
        > 1;

    rsx! {
        div { class: "mini-diagram flex flex-col overflow-hidden rounded-[8px] border border-border bg-surface",
            div { class: "flex items-center gap-2 border-b border-border px-3 py-2",
                IconDiagram { class: "h-3.5 w-3.5 flex-none text-accent" }
                span { class: "min-w-0 truncate text-xs text-fg",
                    if caption.is_empty() {
                        "Diagram"
                    } else {
                        "{caption}"
                    }
                }
                span { class: "flex-none font-mono text-[11px] text-fg-faint",
                    if count == 1 {
                        "1 table"
                    } else {
                        "{count} tables"
                    }
                }
                button {
                    r#type: "button",
                    class: "ml-auto flex-none rounded-[5px] px-1.5 py-0.5 text-[11px] text-fg-muted transition hover:bg-bg hover:text-fg",
                    onclick: move |_| on_open.call(()),
                    "Open in diagram"
                }
            }
            div {
                class: "relative overflow-hidden bg-bg",
                style: "height: {full_height * scale}px;",
                onresize: move |event| {
                    if let Ok(size) = event.data().get_border_box_size() {
                        width.set(size.width);
                    }
                },
                div {
                    class: "absolute left-0 top-0 origin-top-left",
                    style: "width: {full_width}px; height: {full_height}px; transform: scale({scale}) translate({offset.x}px, {offset.y}px);",
                    svg {
                        class: "pointer-events-none absolute left-0 top-0 overflow-visible",
                        width: "1",
                        height: "1",
                        for edge in edges.iter() {
                            {
                                let lit = focus.as_ref().is_some_and(|f| edge.touches(f));
                                let class = EdgeStyle::pick(lit, false, focus.is_some()).stroke_class();
                                let markers = edge_markers(&edge.geometry);
                                rsx! {
                                    g {
                                        key: "{edge.id}",
                                        class: "{class}",
                                        fill: "none",
                                        stroke_width: if lit { "2" } else { "1.25" },
                                        stroke_linecap: "round",
                                        path { d: "{edge.geometry.path}" }
                                        path { d: "{markers}" }
                                    }
                                }
                            }
                        }
                    }
                    for (key, schema_name, table) in visible.iter() {
                        if let Some(position) = layout.position(key) {
                            {
                                let enter_key = key.clone();
                                let border = if focus.as_ref() == Some(key) {
                                    "border-accent"
                                } else {
                                    "border-border"
                                };
                                rsx! {
                                    div {
                                        key: "{key}",
                                        "data-table": "{key}",
                                        class: "absolute overflow-hidden rounded-[6px] border bg-surface {border}",
                                        style: "left: {position.x}px; top: {position.y}px; width: {CARD_WIDTH}px; height: {card_height(table.columns.len())}px;",
                                        onmouseenter: move |_| hovered.set(Some(enter_key.clone())),
                                        onmouseleave: move |_| hovered.set(None),
                                        div {
                                            class: "flex items-center gap-2 border-b border-border px-3",
                                            style: "height: {HEADER_HEIGHT}px;",
                                            span { class: "min-w-0 truncate font-mono text-xs font-medium text-fg",
                                                if show_schema_prefix {
                                                    span { class: "text-fg-faint", "{schema_name}." }
                                                }
                                                "{table.name}"
                                            }
                                        }
                                        div { style: "padding-bottom: {CARD_PADDING}px;",
                                            for column in table.columns.iter() {
                                                {
                                                    let is_fk = table.is_foreign_key_column(&column.name);
                                                    let lit = lit_columns.contains(&(key.clone(), column.name.clone()));
                                                    let name_class = column_name_class(lit);
                                                    rsx! {
                                                        div {
                                                            key: "{column.name}",
                                                            class: "flex items-center gap-2 px-3 font-mono text-[11px]",
                                                            style: "height: {ROW_HEIGHT}px;",
                                                            KeyBadge { primary: column.is_primary_key, foreign: is_fk }
                                                            span { class: "{name_class}", "{column.name}" }
                                                            span { class: "ml-auto min-w-0 truncate text-fg-faint", "{column.data_type}" }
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
                }
            }
        }
    }
}
