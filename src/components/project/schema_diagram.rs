use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;

use super::schema_tree::format_row_estimate;
use crate::components::{use_toast, IconSearch};
use crate::db::schema::{SchemaSnapshot, TableInfo};
use crate::state::diagram::{
    card_height, edge_geometry, table_key, tables, DiagramLayout, EdgeGeometry, Point,
    CARD_PADDING, CARD_WIDTH, HEADER_HEIGHT, ROW_HEIGHT,
};

const MIN_ZOOM: f64 = 0.2;
const MAX_ZOOM: f64 = 2.0;
const ZOOM_STEP: f64 = 1.2;
const FIT_PADDING: f64 = 32.0;
/// Pointer travel (screen px) below which a press counts as a click.
const CLICK_SLOP: f64 = 3.0;
const GRID_SIZE: f64 = 20.0;

#[derive(Debug, Clone, PartialEq)]
enum Drag {
    Card {
        key: String,
        start: Point,
        origin: Point,
        moved: bool,
    },
    Pan {
        start: Point,
        origin: Point,
        moved: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Emphasis {
    Normal,
    Focus,
    Neighbour,
    Dimmed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Viewport {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

struct Edge {
    id: String,
    from_key: String,
    to_key: String,
    from_columns: Vec<String>,
    to_columns: Vec<String>,
    geometry: EdgeGeometry,
}

const fn client_point(point: dioxus::html::geometry::ClientPoint) -> Point {
    Point {
        x: point.x,
        y: point.y,
    }
}

const fn clamp_zoom(zoom: f64) -> f64 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// Pan/zoom that frames `bounds` (top-left, bottom-right in diagram space)
/// inside the viewport, never zooming in past 100%.
fn fit_view(bounds: (Point, Point), viewport: Viewport) -> (Point, f64) {
    let (min, max) = bounds;
    let width = (max.x - min.x).max(1.0);
    let height = (max.y - min.y).max(1.0);
    let zoom = clamp_zoom(
        (2.0f64.mul_add(-FIT_PADDING, viewport.width) / width)
            .min(2.0f64.mul_add(-FIT_PADDING, viewport.height) / height)
            .min(1.0),
    );
    let pan = Point {
        x: min
            .x
            .mul_add(-zoom, width.mul_add(-zoom, viewport.width) / 2.0),
        y: min
            .y
            .mul_add(-zoom, height.mul_add(-zoom, viewport.height) / 2.0),
    };
    (pan, zoom)
}

/// Zooms keeping the diagram point under `anchor` (viewport-relative) fixed.
fn zoom_at(pan: Point, zoom: f64, new_zoom: f64, anchor: Point) -> Point {
    let new_zoom = clamp_zoom(new_zoom);
    let world_x = (anchor.x - pan.x) / zoom;
    let world_y = (anchor.y - pan.y) / zoom;
    Point {
        x: world_x.mul_add(-new_zoom, anchor.x),
        y: world_y.mul_add(-new_zoom, anchor.y),
    }
}

fn matches_filter(key: &str, table: &TableInfo, needle: &str) -> bool {
    needle.is_empty()
        || key.to_lowercase().contains(needle)
        || table
            .columns
            .iter()
            .any(|column| column.name.to_lowercase().contains(needle))
}

fn column_index(table: &TableInfo, name: Option<&String>) -> usize {
    name.and_then(|name| table.columns.iter().position(|c| &c.name == name))
        .unwrap_or(0)
}

fn build_edges(visible: &[(String, &str, &TableInfo)], layout: &DiagramLayout) -> Vec<Edge> {
    let by_key: HashMap<&str, &TableInfo> = visible
        .iter()
        .map(|(key, _, table)| (key.as_str(), *table))
        .collect();
    let mut edges = Vec::new();
    for (key, _, table) in visible {
        let Some(from_card) = layout.position(key) else {
            continue;
        };
        for fk in &table.foreign_keys {
            let to_key = table_key(&fk.ref_schema, &fk.ref_table);
            let (Some(target), Some(to_card)) =
                (by_key.get(to_key.as_str()), layout.position(&to_key))
            else {
                continue;
            };
            edges.push(Edge {
                id: format!("{key}.{}", fk.name),
                from_key: key.clone(),
                to_key,
                from_columns: fk.columns.clone(),
                to_columns: fk.ref_columns.clone(),
                geometry: edge_geometry(
                    from_card,
                    column_index(table, fk.columns.first()),
                    to_card,
                    column_index(target, fk.ref_columns.first()),
                ),
            });
        }
    }
    edges
}

/// "Many" crow's foot at the referencing end, a bar at the referenced end.
fn edge_markers(edge: &EdgeGeometry) -> String {
    let (f, fd) = (edge.from, edge.from_dir);
    let (t, td) = (edge.to, edge.to_dir);
    let foot = 10.0;
    format!(
        "M{:.1} {:.1} L{:.1} {:.1} M{:.1} {:.1} L{:.1} {:.1} M{:.1} {:.1} L{:.1} {:.1}",
        fd.mul_add(foot, f.x),
        f.y,
        f.x,
        f.y - 5.0,
        fd.mul_add(foot, f.x),
        f.y,
        f.x,
        f.y + 5.0,
        td.mul_add(8.0, t.x),
        t.y - 5.0,
        td.mul_add(8.0, t.x),
        t.y + 5.0,
    )
}

const fn card_class(emphasis: Emphasis) -> &'static str {
    match emphasis {
        Emphasis::Focus => "border-accent shadow-lg",
        Emphasis::Neighbour => "border-accent-border",
        Emphasis::Dimmed => "border-border opacity-35",
        Emphasis::Normal => "border-border",
    }
}

const TOOL_BUTTON: &str = "flex h-7 items-center rounded-[6px] border border-border bg-surface px-2 text-xs text-fg-muted transition hover:text-fg";

#[component]
pub fn SchemaDiagram(
    project_id: String,
    connected: bool,
    schema_loading: bool,
    schema: Option<SchemaSnapshot>,
) -> Element {
    let mut layout = use_signal(DiagramLayout::default);
    let mut synced = use_signal(|| None::<SchemaSnapshot>);
    let mut pan = use_signal(|| Point { x: 24.0, y: 24.0 });
    let mut zoom = use_signal(|| 1.0_f64);
    let mut drag = use_signal(|| None::<Drag>);
    let mut selected = use_signal(|| None::<String>);
    let mut hovered = use_signal(|| None::<String>);
    let mut filter = use_signal(String::new);
    let mut schema_filter = use_signal(|| None::<String>);
    let mut viewport = use_signal(|| None::<Viewport>);
    let mut mounted = use_signal(|| None::<Rc<MountedData>>);
    let mut fit_requested = use_signal(|| true);
    let mut toast = use_toast();

    // Schema is a plain prop, so (as in `OutputCanvas`) a changed snapshot is
    // detected inline against the last one the layout was merged with. The
    // saved layout is read from disk only on the first merge.
    if let Some(snapshot) = &schema {
        if synced.read().as_ref() != Some(snapshot) {
            let base = if synced.read().is_none() {
                DiagramLayout::load(&project_id)
            } else {
                layout()
            };
            let merged = base.merged(snapshot);
            if merged != base {
                if let Err(error) = merged.save(&project_id) {
                    toast.warning(format!("Could not save the diagram layout: {error}"));
                }
            }
            layout.set(merged);
            synced.set(Some(snapshot.clone()));
        }
    }

    let mut save_layout = {
        let project_id = project_id;
        move || {
            if let Err(error) = layout.read().save(&project_id) {
                toast.warning(format!("Could not save the diagram layout: {error}"));
            }
        }
    };

    let measure = move || {
        spawn(async move {
            let Some(element) = mounted() else {
                return;
            };
            if let Ok(rect) = element.get_client_rect().await {
                viewport.set(Some(Viewport {
                    left: rect.origin.x,
                    top: rect.origin.y,
                    width: rect.size.width,
                    height: rect.size.height,
                }));
            }
        });
    };

    let Some(snapshot) = schema else {
        let message = if !connected && !schema_loading {
            "Not connected. Connect to the database to see its schema diagram."
        } else if schema_loading {
            "Loading schema…"
        } else {
            "The schema hasn't been loaded yet. Refresh the schema to draw the diagram."
        };
        return rsx! {
            div {
                id: "schema-diagram-empty",
                class: "flex flex-1 items-center justify-center p-8 text-sm text-fg-muted",
                "{message}"
            }
        };
    };

    let schema_names: Vec<String> = snapshot.schemas.iter().map(|s| s.name.clone()).collect();
    let active_schema = schema_filter().filter(|name| schema_names.contains(name));
    let visible: Vec<(String, &str, &TableInfo)> = tables(&snapshot)
        .filter(|(_, schema, _)| active_schema.as_deref().is_none_or(|name| name == *schema))
        .collect();

    if visible.is_empty() {
        return rsx! {
            div {
                id: "schema-diagram-empty",
                class: "flex flex-1 items-center justify-center p-8 text-sm text-fg-muted",
                "No tables to show."
            }
        };
    }

    let layout_now = layout.read().clone();
    let bounds = visible
        .iter()
        .filter_map(|(key, _, table)| {
            layout_now
                .position(key)
                .map(|p| (p, card_height(table.columns.len())))
        })
        .fold(None::<(Point, Point)>, |acc, (p, h)| {
            let (min, max) = acc.unwrap_or((p, p));
            Some((
                Point {
                    x: min.x.min(p.x),
                    y: min.y.min(p.y),
                },
                Point {
                    x: max.x.max(p.x + CARD_WIDTH),
                    y: max.y.max(p.y + h),
                },
            ))
        });

    if fit_requested() {
        if let (Some(bounds), Some(view)) = (bounds, viewport()) {
            let (new_pan, new_zoom) = fit_view(bounds, view);
            pan.set(new_pan);
            zoom.set(new_zoom);
            fit_requested.set(false);
        }
    }

    let edges = build_edges(&visible, &layout_now);
    let placed: Vec<(&String, &str, &TableInfo, Point)> = visible
        .iter()
        .filter_map(|(key, schema, table)| {
            layout_now
                .position(key)
                .map(|position| (key, *schema, *table, position))
        })
        .collect();
    let focus = hovered().or_else(&*selected);
    let focus = focus.filter(|key| visible.iter().any(|(k, _, _)| k == key));
    let neighbours: HashSet<String> = focus.as_ref().map_or_else(HashSet::new, |focus| {
        edges
            .iter()
            .filter_map(|edge| {
                if &edge.from_key == focus {
                    Some(edge.to_key.clone())
                } else if &edge.to_key == focus {
                    Some(edge.from_key.clone())
                } else {
                    None
                }
            })
            .collect()
    });
    let mut focus_columns: HashMap<&str, HashSet<&str>> = HashMap::new();
    if let Some(focus) = &focus {
        for edge in edges
            .iter()
            .filter(|e| &e.from_key == focus || &e.to_key == focus)
        {
            for column in &edge.from_columns {
                focus_columns
                    .entry(edge.from_key.as_str())
                    .or_default()
                    .insert(column.as_str());
            }
            for column in &edge.to_columns {
                focus_columns
                    .entry(edge.to_key.as_str())
                    .or_default()
                    .insert(column.as_str());
            }
        }
    }
    let needle = filter().trim().to_lowercase();
    let matching: HashSet<&str> = visible
        .iter()
        .filter(|(key, _, table)| matches_filter(key, table, &needle))
        .map(|(key, _, _)| key.as_str())
        .collect();
    let show_schema_prefix = schema_names.len() > 1;

    let pan_now = pan();
    let zoom_now = zoom();
    let grid = GRID_SIZE * zoom_now;
    let zoom_percent = (zoom_now * 100.0).round();

    let mut zoom_by = move |factor: f64| {
        let Some(view) = viewport() else {
            return;
        };
        let center = Point {
            x: view.width / 2.0,
            y: view.height / 2.0,
        };
        let new_zoom = clamp_zoom(zoom() * factor);
        pan.set(zoom_at(pan(), zoom(), new_zoom, center));
        zoom.set(new_zoom);
    };

    let mut save_on_auto = save_layout.clone();
    let auto_snapshot = snapshot.clone();
    let mut end_drag = move || {
        let Some(finished) = drag() else {
            return;
        };
        drag.set(None);
        match finished {
            Drag::Card { moved: true, .. } => save_layout(),
            Drag::Card { key, .. } => {
                let same = selected().as_deref() == Some(key.as_str());
                selected.set((!same).then_some(key));
            }
            Drag::Pan { moved: false, .. } => selected.set(None),
            Drag::Pan { .. } => {}
        }
    };
    let mut end_drag_on_leave = end_drag.clone();

    rsx! {
        div { class: "flex min-h-0 flex-1 flex-col",
            div {
                id: "schema-diagram-toolbar",
                class: "flex flex-shrink-0 items-center gap-2 border-b border-border px-3 py-2",
                div { class: "flex h-7 w-56 items-center gap-1.5 rounded-[6px] border border-border bg-bg px-2",
                    IconSearch { class: "h-3.5 w-3.5 flex-none text-fg-faint" }
                    input {
                        id: "schema-diagram-filter",
                        r#type: "text",
                        placeholder: "Filter tables or columns…",
                        class: "w-full bg-transparent text-xs text-fg outline-none placeholder:text-fg-faint",
                        value: "{filter}",
                        oninput: move |event| filter.set(event.value()),
                    }
                }
                if show_schema_prefix {
                    select {
                        id: "schema-diagram-schema",
                        aria_label: "Schema",
                        class: "h-7 rounded-[6px] border border-border bg-bg px-2 text-xs text-fg outline-none",
                        onchange: move |event| {
                            let value = event.value();
                            schema_filter.set((!value.is_empty()).then_some(value));
                            fit_requested.set(true);
                        },
                        option { value: "", selected: active_schema.is_none(), "All schemas" }
                        for name in schema_names.iter() {
                            option {
                                value: "{name}",
                                selected: active_schema.as_deref() == Some(name.as_str()),
                                "{name}"
                            }
                        }
                    }
                }
                div { class: "flex-1" }
                button {
                    r#type: "button",
                    class: TOOL_BUTTON,
                    aria_label: "Auto-layout",
                    onclick: move |_| {
                        layout.set(DiagramLayout::auto(&auto_snapshot));
                        save_on_auto();
                        fit_requested.set(true);
                    },
                    "Auto-layout"
                }
                button {
                    r#type: "button",
                    class: TOOL_BUTTON,
                    aria_label: "Fit to view",
                    onclick: move |_| fit_requested.set(true),
                    "Fit"
                }
                div { class: "flex items-center",
                    button {
                        r#type: "button",
                        class: "{TOOL_BUTTON} rounded-r-none",
                        aria_label: "Zoom out",
                        onclick: move |_| zoom_by(1.0 / ZOOM_STEP),
                        "−"
                    }
                    span {
                        id: "schema-diagram-zoom",
                        class: "flex h-7 w-12 items-center justify-center border-y border-border bg-surface text-[11px] text-fg-muted",
                        "{zoom_percent}%"
                    }
                    button {
                        r#type: "button",
                        class: "{TOOL_BUTTON} rounded-l-none",
                        aria_label: "Zoom in",
                        onclick: move |_| zoom_by(ZOOM_STEP),
                        "+"
                    }
                }
            }
            div {
                id: "schema-diagram",
                class: if drag().is_some() { "relative min-h-0 flex-1 cursor-grabbing select-none overflow-hidden bg-bg" } else { "relative min-h-0 flex-1 cursor-default select-none overflow-hidden bg-bg" },
                style: "background-image: radial-gradient(var(--color-border) 1px, transparent 1px); background-size: {grid}px {grid}px; background-position: {pan_now.x}px {pan_now.y}px;",
                onmounted: move |event| {
                    mounted.set(Some(event.data()));
                    measure();
                },
                onresize: move |_| measure(),
                onmousedown: move |event| {
                    if event.trigger_button() == Some(MouseButton::Primary) {
                        drag.set(Some(Drag::Pan {
                            start: client_point(event.client_coordinates()),
                            origin: pan(),
                            moved: false,
                        }));
                    }
                },
                onmousemove: move |event| {
                    let Some(current) = drag() else {
                        return;
                    };
                    let at = client_point(event.client_coordinates());
                    match current {
                        Drag::Card { key, start, origin, moved } => {
                            let (dx, dy) = (at.x - start.x, at.y - start.y);
                            let moved = moved || dx.hypot(dy) > CLICK_SLOP;
                            if moved {
                                layout.with_mut(|layout| {
                                    layout.set_position(&key, Point {
                                        x: origin.x + dx / zoom(),
                                        y: origin.y + dy / zoom(),
                                    });
                                });
                            }
                            drag.set(Some(Drag::Card { key, start, origin, moved }));
                        }
                        Drag::Pan { start, origin, moved } => {
                            let (dx, dy) = (at.x - start.x, at.y - start.y);
                            let moved = moved || dx.hypot(dy) > CLICK_SLOP;
                            pan.set(Point { x: origin.x + dx, y: origin.y + dy });
                            drag.set(Some(Drag::Pan { start, origin, moved }));
                        }
                    }
                },
                onmouseup: move |_| end_drag(),
                onmouseleave: move |_| end_drag_on_leave(),
                onwheel: move |event| {
                    event.prevent_default();
                    let delta = event.delta().strip_units();
                    let modifiers = event.modifiers();
                    if modifiers.ctrl() || modifiers.meta() {
                        let Some(view) = viewport() else {
                            return;
                        };
                        let at = client_point(event.client_coordinates());
                        let anchor = Point { x: at.x - view.left, y: at.y - view.top };
                        let new_zoom = clamp_zoom(zoom() * (-delta.y * 0.01).exp());
                        pan.set(zoom_at(pan(), zoom(), new_zoom, anchor));
                        zoom.set(new_zoom);
                    } else {
                        pan.with_mut(|pan| {
                            pan.x -= delta.x;
                            pan.y -= delta.y;
                        });
                    }
                },
                div {
                    class: "absolute left-0 top-0 origin-top-left",
                    style: "transform: translate({pan_now.x}px, {pan_now.y}px) scale({zoom_now});",
                    svg {
                        class: "pointer-events-none absolute left-0 top-0 overflow-visible",
                        width: "1",
                        height: "1",
                        for edge in edges.iter() {
                            {
                                let touches_focus = focus
                                    .as_ref()
                                    .is_some_and(|f| *f == edge.from_key || *f == edge.to_key);
                                let filtered_out = !matching.contains(edge.from_key.as_str())
                                    || !matching.contains(edge.to_key.as_str());
                                let class = if touches_focus {
                                    "stroke-accent"
                                } else if focus.is_some() || filtered_out {
                                    "stroke-border"
                                } else {
                                    "stroke-fg-faint"
                                };
                                let width = if touches_focus { "2" } else { "1.25" };
                                let markers = edge_markers(&edge.geometry);
                                rsx! {
                                    g {
                                        key: "{edge.id}",
                                        "data-edge": "{edge.id}",
                                        "data-from": "{edge.from_key}",
                                        "data-to": "{edge.to_key}",
                                        class: "{class}",
                                        fill: "none",
                                        stroke_width: "{width}",
                                        stroke_linecap: "round",
                                        path { d: "{edge.geometry.path}" }
                                        path { d: "{markers}" }
                                    }
                                }
                            }
                        }
                    }
                    for (key, schema_name, table, position) in placed.iter().copied() {
                        {
                            let emphasis = match &focus {
                                Some(f) if f == key => Emphasis::Focus,
                                Some(_) if neighbours.contains(key) => Emphasis::Neighbour,
                                Some(_) => Emphasis::Dimmed,
                                None if !matching.contains(key.as_str()) => Emphasis::Dimmed,
                                None => Emphasis::Normal,
                            };
                            let height = card_height(table.columns.len());
                            let card_key = key.clone();
                            let enter_key = key.clone();
                            let rows = table.approx_row_count.map(format_row_estimate);
                            rsx! {
                                div {
                                    key: "{key}",
                                    "data-table": "{key}",
                                    "data-selected": selected().as_deref() == Some(key.as_str()),
                                    class: "absolute overflow-hidden rounded-[6px] border bg-surface transition-[opacity,border-color] {card_class(emphasis)}",
                                    style: "left: {position.x}px; top: {position.y}px; width: {CARD_WIDTH}px; height: {height}px;",
                                    onmousedown: move |event| {
                                        event.stop_propagation();
                                        if event.trigger_button() == Some(MouseButton::Primary) {
                                            drag.set(Some(Drag::Card {
                                                key: card_key.clone(),
                                                start: client_point(event.client_coordinates()),
                                                origin: position,
                                                moved: false,
                                            }));
                                        }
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
                                            {
                                                let is_fk = table.is_foreign_key_column(&column.name);
                                                let lit = focus_columns
                                                    .get(key.as_str())
                                                    .is_some_and(|columns| columns.contains(column.name.as_str()));
                                                let name_class = if lit { "min-w-0 truncate text-accent" } else { "min-w-0 truncate text-fg" };
                                                rsx! {
                                                    div {
                                                        key: "{column.name}",
                                                        "data-column": "{column.name}",
                                                        class: "flex items-center gap-2 px-3 font-mono text-[11px]",
                                                        style: "height: {ROW_HEIGHT}px;",
                                                        span { class: "w-5 flex-none text-[9px] font-medium uppercase tracking-wide text-accent",
                                                            if column.is_primary_key {
                                                                "PK"
                                                            } else if is_fk {
                                                                span { class: "text-steel", "FK" }
                                                            }
                                                        }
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

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    const VIEW: Viewport = Viewport {
        left: 0.0,
        top: 0.0,
        width: 1000.0,
        height: 600.0,
    };

    #[test]
    fn fit_centres_small_diagrams_without_zooming_in() {
        let bounds = (Point { x: 0.0, y: 0.0 }, Point { x: 200.0, y: 100.0 });
        let (pan, zoom) = fit_view(bounds, VIEW);
        assert_eq!(zoom, 1.0);
        assert_eq!(pan, Point { x: 400.0, y: 250.0 });
    }

    #[test]
    fn fit_zooms_out_to_frame_large_diagrams() {
        let bounds = (
            Point { x: 100.0, y: 0.0 },
            Point {
                x: 2100.0,
                y: 500.0,
            },
        );
        let (pan, zoom) = fit_view(bounds, VIEW);
        assert!(zoom < 1.0);
        assert!(2100.0f64.mul_add(zoom, pan.x) <= VIEW.width);
        assert!(100.0f64.mul_add(zoom, pan.x) >= 0.0);
    }

    #[test]
    fn zoom_keeps_the_anchor_point_fixed() {
        let pan = Point { x: 50.0, y: 20.0 };
        let anchor = Point { x: 300.0, y: 200.0 };
        let new_pan = zoom_at(pan, 1.0, 1.5, anchor);
        let world_before = ((anchor.x - pan.x) / 1.0, (anchor.y - pan.y) / 1.0);
        let world_after = ((anchor.x - new_pan.x) / 1.5, (anchor.y - new_pan.y) / 1.5);
        assert!((world_before.0 - world_after.0).abs() < 1e-9);
        assert!((world_before.1 - world_after.1).abs() < 1e-9);
    }

    #[test]
    fn zoom_is_clamped() {
        assert_eq!(clamp_zoom(10.0), MAX_ZOOM);
        assert_eq!(clamp_zoom(0.01), MIN_ZOOM);
    }

    #[test]
    fn filter_matches_table_or_column_names() {
        let table = TableInfo {
            name: "orders".to_string(),
            columns: vec![crate::db::schema::ColumnInfo {
                name: "customer_id".to_string(),
                ..Default::default()
            }],
            ..TableInfo::default()
        };
        assert!(matches_filter("public.orders", &table, ""));
        assert!(matches_filter("public.orders", &table, "order"));
        assert!(matches_filter("public.orders", &table, "customer"));
        assert!(!matches_filter("public.orders", &table, "invoice"));
    }
}
