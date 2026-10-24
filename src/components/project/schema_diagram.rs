use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;

use super::schema_tree::format_row_estimate;
use crate::components::js::copy_to_clipboard;
use crate::components::{
    use_toast, HexagonMark, IconCodeBrackets, IconDiagram, IconEyeOpen, IconPencil, IconRefresh,
    IconSearch, ToastState,
};
use crate::db::profile::{self, Profile};
use crate::db::schema::{SchemaSnapshot, TableInfo};
use crate::state::diagram::{
    card_height, edge_geometry, table_key, tables, DiagramLayout, EdgeGeometry, Point,
    CARD_PADDING, CARD_WIDTH, GROUP_LABEL_HEIGHT, HEADER_HEIGHT, ROW_HEIGHT,
};
use crate::state::notes::{Note, NoteAuthor};
use crate::state::{now_secs, ProjectStateManager, SettingsState};
use crate::views::diagram_session::{toggle, use_diagram, AskRequest, DiagramSession};

const MIN_ZOOM: f64 = 0.2;
const MAX_ZOOM: f64 = 2.0;
const ZOOM_STEP: f64 = 1.2;
const FIT_PADDING: f64 = 32.0;
/// Pointer travel (screen px) below which a press counts as a click.
const CLICK_SLOP: f64 = 3.0;
const GRID_SIZE: f64 = 20.0;

/// Preset questions in the selection's context menu (#212).
const ASK_PRESETS: [(&str, &str); 4] = [
    (
        "Explain how these relate",
        "Explain how these tables relate to each other.",
    ),
    (
        "Write a query joining these",
        "Write a query that joins these tables, and explain the join conditions.",
    ),
    (
        "What's missing or odd here?",
        "Look at these tables: is anything missing, inconsistent or odd in how they're modelled?",
    ),
    (
        "Show sample rows",
        "Show a few sample rows from each of these tables.",
    ),
];

/// Group region colours, cycled by group index. Spelled out in full so
/// Tailwind sees every class.
const GROUP_STYLES: [&str; 4] = [
    "border-accent/50 bg-accent/5 text-accent",
    "border-steel/50 bg-steel/5 text-steel",
    "border-success/50 bg-success/5 text-success",
    "border-error/50 bg-error/5 text-error-text",
];

#[derive(Debug, Clone, PartialEq)]
enum Drag {
    Card {
        key: String,
        start: Point,
        origin: Point,
        moved: bool,
        shift: bool,
    },
    Pan {
        start: Point,
        origin: Point,
        moved: bool,
    },
    /// Shift-drag on the background: a selection rectangle, in client px.
    Lasso { start: Point, current: Point },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Emphasis {
    Normal,
    Focus,
    Selected,
    Path,
    Neighbour,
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
    key_name: String,
    from_columns: Vec<String>,
    to_columns: Vec<String>,
    geometry: EdgeGeometry,
}

#[derive(Debug, Clone, PartialEq)]
struct ContextMenu {
    x: f64,
    y: f64,
    tables: Vec<String>,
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

/// A viewport-relative screen point in diagram coordinates.
fn to_world(screen: Point, pan: Point, zoom: f64) -> Point {
    Point {
        x: (screen.x - pan.x) / zoom,
        y: (screen.y - pan.y) / zoom,
    }
}

/// Cards (key, top-left, height) that overlap the rectangle spanned by `a`
/// and `b`, both in diagram coordinates.
fn cards_in_rect(a: Point, b: Point, cards: &[(String, Point, f64)]) -> Vec<String> {
    let (left, right) = (a.x.min(b.x), a.x.max(b.x));
    let (top, bottom) = (a.y.min(b.y), a.y.max(b.y));
    cards
        .iter()
        .filter(|(_, p, height)| {
            p.x < right && p.x + CARD_WIDTH > left && p.y < bottom && p.y + height > top
        })
        .map(|(key, _, _)| key.clone())
        .collect()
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
                key_name: fk.name.clone(),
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
        Emphasis::Selected => "border-accent ring-2 ring-accent/40",
        Emphasis::Path => "border-success shadow-lg ring-2 ring-success/40",
        Emphasis::Neighbour => "border-accent-border",
        Emphasis::Normal => "border-border",
    }
}

/// "just now", "5 min ago", "3 h ago" or "2 d ago".
fn age_label(then: u64, now: u64) -> String {
    let seconds = now.saturating_sub(then);
    match seconds {
        0..60 => "just now".to_string(),
        60..3_600 => format!("{}m ago", seconds / 60),
        3_600..86_400 => format!("{}h ago", seconds / 3_600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

/// The table part of a short label: no `public.` prefix.
fn short_table(key: &str) -> &str {
    key.strip_prefix("public.").unwrap_or(key)
}

/// A rounded box holding a few toolbar controls.
const TOOL_GROUP: &str =
    "flex h-9 flex-none items-center rounded-[8px] border border-border bg-surface";
const ICON_BUTTON: &str = "flex h-7 w-7 items-center justify-center rounded-[5px] text-fg-muted transition hover:bg-bg hover:text-fg";
const SWITCH: &str =
    "relative flex h-5 w-9 flex-none items-center rounded-full p-0.5 transition-colors";
const SWITCH_KNOB: &str = "h-4 w-4 rounded-full shadow transition-transform";
/// Two crow's feet facing each other: the relations overlay.
const RELATIONS_ICON: &str = "M3 7l5 5-5 5M21 7l-5 5 5 5M8 12h8";
/// Three linked nodes: auto-layout.
const LAYOUT_ICON: &str = "M4 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0M16 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0M10 18a2 2 0 1 0 4 0a2 2 0 1 0-4 0M8 6h8M7 8l4 8M17 8l-4 8";
/// A bin with a lid: delete.
const TRASH_ICON: &str = "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3";
/// A page with lines: notes.
const NOTE_ICON: &str = "M7 3h7l4 4v14H7zM10 11h5M10 15h4";
/// A table outline: the side panel's header.
const TABLE_ICON: &str = "M4 5h16v14H4zM4 10h16M10 10v9";
/// Four corners: fit to view.
const FIT_ICON: &str = "M4 9V5a1 1 0 0 1 1-1h4M15 4h4a1 1 0 0 1 1 1v4M20 15v4a1 1 0 0 1-1 1h-4M9 20H5a1 1 0 0 1-1-1v-4";
const TOOL_BUTTON: &str = "flex h-7 items-center rounded-[6px] border border-border bg-surface px-2 text-xs text-fg-muted transition hover:text-fg";
const MENU_ITEM: &str = "flex w-full items-center gap-2.5 rounded-[6px] px-2.5 py-1.5 text-left text-xs text-fg transition hover:bg-bg";
const MENU_ICON: &str = "h-4 w-4 flex-none text-fg-muted";
const MENU_HEADING: &str = "font-mono text-[10px] uppercase tracking-[0.14em] text-fg-faint";

/// Runs the profiling queries against the project's connection and shows
/// the result (#219).
fn refresh_profile(
    session: &DiagramSession,
    projects: Signal<ProjectStateManager>,
    project_id: &str,
    snapshot: SchemaSnapshot,
    timeout: std::time::Duration,
    mut toast: ToastState,
) {
    let mut profiling = session.profiling;
    if profiling() {
        return;
    }
    let driver = projects
        .peek()
        .get_project(project_id)
        .map(|project| project.driver().clone());
    let Some(mut driver) = driver else {
        return;
    };
    let session = *session;
    profiling.set(true);
    spawn(async move {
        let result = profile::run(&mut driver, &snapshot, timeout, now_secs()).await;
        if let Err(error) = session.set_profile(result) {
            toast.warning(error);
        }
        profiling.set(false);
    });
}

#[component]
pub fn SchemaDiagram(
    project_id: String,
    connected: bool,
    schema_loading: bool,
    schema: Option<SchemaSnapshot>,
) -> Element {
    let session = use_diagram();
    let DiagramSession {
        mut layout,
        mut synced,
        notes,
        profile,
        mut overlay,
        profiling,
        mut selection,
        mut pan,
        mut zoom,
        mut fit_requested,
        mut join_path,
        mut view,
        mut ask,
        ..
    } = session;
    let projects = use_context::<Signal<ProjectStateManager>>();
    let settings = use_context::<Signal<SettingsState>>();
    let mut drag = use_signal(|| None::<Drag>);
    let mut hovered = use_signal(|| None::<String>);
    let mut filter = use_signal(String::new);
    let mut schema_filter = use_signal(|| None::<String>);
    let mut viewport = use_signal(|| None::<Viewport>);
    let mut mounted = use_signal(|| None::<Rc<MountedData>>);
    let mut menu = use_signal(|| None::<ContextMenu>);
    // The table whose notes the side panel shows; `compose` focuses its
    // composer (opened from a card's "+").
    let mut notes_for = use_signal(|| None::<String>);
    let mut compose = use_signal(|| false);
    let mut renaming = use_signal(|| None::<(String, String)>);
    let mut view_name = use_signal(String::new);
    let mut toast = use_toast();

    // Profiles while the relations overlay is on and there's no profile
    // yet, it's old, or the schema has keys it never looked at (#219).
    let auto_project = project_id.clone();
    use_effect(move || {
        let on = overlay();
        let Some(snapshot) = synced() else {
            return;
        };
        if !on || *profiling.peek() {
            return;
        }
        let stale = profile
            .peek()
            .as_ref()
            .is_none_or(|profile| profile.is_stale(&snapshot, now_secs()));
        if stale {
            let timeout = settings.peek().query_timeout();
            refresh_profile(&session, projects, &auto_project, snapshot, timeout, toast);
        }
    });

    // Schema is a plain prop, so (as in `OutputCanvas`) a changed snapshot is
    // detected inline against the last one the layout was merged with.
    if let Some(snapshot) = &schema {
        if synced.peek().as_ref() != Some(snapshot) {
            let base = layout.peek().clone();
            let merged = base.merged(snapshot);
            if merged != base {
                layout.set(merged);
                if let Err(error) = session.save_layout() {
                    toast.warning(error);
                }
            }
            synced.set(Some(snapshot.clone()));
        }
    }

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

    let active_view = view();
    let schema_names: Vec<String> = snapshot.schemas.iter().map(|s| s.name.clone()).collect();
    let active_schema = schema_filter().filter(|name| schema_names.contains(name));
    let visible: Vec<(String, &str, &TableInfo)> = tables(&snapshot)
        .filter(|(key, schema, _)| {
            active_view.as_ref().map_or_else(
                || active_schema.as_deref().is_none_or(|name| name == *schema),
                |view| view.tables.contains(key),
            )
        })
        .collect();

    if visible.is_empty() && active_view.is_none() {
        return rsx! {
            div {
                id: "schema-diagram-empty",
                class: "flex flex-1 items-center justify-center p-8 text-sm text-fg-muted",
                "No tables to show."
            }
        };
    }

    // A view draws with its own layout; dragging in it never touches the
    // saved one.
    let layout_now = active_view
        .as_ref()
        .map_or_else(|| layout.read().clone(), |view| view.layout.clone());
    let visible_keys: HashSet<String> = visible.iter().map(|(key, _, _)| key.clone()).collect();
    let visible_snapshot = crate::db::schema_graph::subset(&snapshot, &visible_keys);
    let bounds = layout_now.bounds(&visible_snapshot);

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
    let regions = if active_view.is_none() {
        layout_now.group_regions(&visible_snapshot)
    } else {
        Vec::new()
    };

    let selected = selection();
    let focus = hovered().or_else(|| match selected.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    });
    let focus = focus.filter(|key| visible_keys.contains(key));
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
    // Relations between two selected tables are lit like the focus's.
    let between_selected = |from: &String, to: &String| {
        selected.len() > 1 && selected.contains(from) && selected.contains(to)
    };
    let lit = |from: &String, to: &String| {
        focus.as_ref().is_some_and(|f| f == from || f == to) || between_selected(from, to)
    };
    let mut focus_columns: HashMap<&str, HashSet<&str>> = HashMap::new();
    for edge in edges.iter().filter(|e| lit(&e.from_key, &e.to_key)) {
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
    let needle = filter().trim().to_lowercase();
    let matching: HashSet<&str> = visible
        .iter()
        .filter(|(key, _, table)| matches_filter(key, table, &needle))
        .map(|(key, _, _)| key.as_str())
        .collect();
    let show_schema_prefix = schema_names.len() > 1;

    // The agent's latest join path (#213).
    let path = join_path();
    let path_tables: HashSet<&str> = path
        .iter()
        .flat_map(|p| p.tables.iter().map(String::as_str))
        .collect();
    let path_edges: HashSet<String> = path
        .iter()
        .flat_map(|p| p.edges.iter().map(|(owner, key)| format!("{owner}.{key}")))
        .collect();

    // The data-health overlay (#219).
    let profile_now: Option<Profile> = profile();
    let overlay_on = overlay() && profile_now.is_some();
    let notes_now = notes.read().clone();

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

    // Moves a card in whichever layout is showing.
    let mut place = move |key: &str, point: Point| {
        if view.peek().is_some() {
            view.with_mut(|view| {
                if let Some(view) = view {
                    view.layout.set_position(key, point);
                }
            });
        } else {
            layout.with_mut(|layout| layout.set_position(key, point));
        }
    };

    let lasso_cards: Vec<(String, Point, f64)> = placed
        .iter()
        .map(|(key, _, table, p)| ((*key).clone(), *p, card_height(table.columns.len())))
        .collect();
    let mut end_drag = move || {
        let Some(finished) = drag() else {
            return;
        };
        drag.set(None);
        match finished {
            Drag::Card { moved: true, .. } => {
                if view.peek().is_none() {
                    if let Err(error) = session.save_layout() {
                        toast.warning(error);
                    }
                }
            }
            Drag::Card {
                key, shift: true, ..
            } => selection.with_mut(|s| toggle(s, &key)),
            Drag::Card { key, .. } => {
                let same = selection.peek().as_slice() == [key.clone()];
                selection.set(if same { Vec::new() } else { vec![key] });
            }
            Drag::Pan { moved: false, .. } => selection.set(Vec::new()),
            Drag::Pan { .. } => {}
            Drag::Lasso { start, current } => {
                let Some(port) = viewport() else {
                    return;
                };
                let offset = |p: Point| Point {
                    x: p.x - port.left,
                    y: p.y - port.top,
                };
                let a = to_world(offset(start), pan(), zoom());
                let b = to_world(offset(current), pan(), zoom());
                let caught = cards_in_rect(a, b, &lasso_cards);
                selection.with_mut(|s| {
                    for key in caught {
                        if !s.contains(&key) {
                            s.push(key);
                        }
                    }
                });
            }
        }
    };
    let mut end_drag_on_leave = end_drag.clone();

    let relayout_snapshot = snapshot.clone();
    let profile_snapshot = snapshot.clone();
    let profile_project = project_id;
    let saved_views = layout.read().views.clone();
    let lasso_rect = match (drag(), viewport()) {
        (Some(Drag::Lasso { start, current }), Some(port)) => Some((
            start.x.min(current.x) - port.left,
            start.y.min(current.y) - port.top,
            (start.x - current.x).abs(),
            (start.y - current.y).abs(),
        )),
        _ => None,
    };
    let view_snapshot = snapshot.clone();

    rsx! {
        div { class: "relative flex min-h-0 flex-1 flex-col",
            onclick: move |_| menu.set(None),
            div {
                id: "schema-diagram-toolbar",
                class: "flex flex-shrink-0 flex-wrap items-center gap-2 border-b border-border px-3 py-2",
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
                if show_schema_prefix && active_view.is_none() {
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
                if !saved_views.is_empty() {
                    select {
                        id: "schema-diagram-views",
                        aria_label: "Saved views",
                        class: "h-7 rounded-[6px] border border-border bg-bg px-2 text-xs text-fg outline-none",
                        onchange: move |event| {
                            let name = event.value();
                            let saved = layout.peek().views.iter().find(|v| v.name == name).cloned();
                            if let Some(saved) = saved {
                                session.open_view(saved.tables, saved.caption, Some(saved.name), Some(&view_snapshot));
                            }
                        },
                        option {
                            value: "",
                            selected: active_view.as_ref().and_then(|v| v.saved_as.as_ref()).is_none(),
                            "Views…"
                        }
                        for saved in saved_views.iter() {
                            option {
                                value: "{saved.name}",
                                selected: active_view.as_ref().and_then(|v| v.saved_as.as_deref()) == Some(saved.name.as_str()),
                                "{saved.name}"
                            }
                        }
                    }
                }
                div { class: "flex-1" }
                div {
                    id: "schema-diagram-relations",
                    class: "{TOOL_GROUP} gap-2.5 px-3",
                    title: "Show the observed cardinality of each relation",
                    ToolIcon {
                        path: RELATIONS_ICON,
                        class: if overlay() { "h-4 w-4 flex-none text-accent" } else { "h-4 w-4 flex-none text-fg-faint" },
                    }
                    button {
                        id: "schema-diagram-overlay",
                        r#type: "button",
                        role: "switch",
                        aria_label: "Relations",
                        "aria-checked": overlay(),
                        class: if overlay() { "{SWITCH} bg-accent" } else { "{SWITCH} bg-border" },
                        onclick: move |_| {
                            let on = !overlay();
                            overlay.set(on);
                        },
                        span { class: if overlay() { "{SWITCH_KNOB} translate-x-4 bg-bg" } else { "{SWITCH_KNOB} translate-x-0 bg-fg-muted" } }
                    }
                    span { class: "text-xs text-fg", "Relations" }
                    if profiling() || profile_now.is_some() {
                        span { class: "h-4 w-px bg-border" }
                        span {
                            id: "schema-diagram-profile-age",
                            class: "font-mono text-[11px] text-fg-faint",
                            if profiling() {
                                "profiling…"
                            } else if let Some(profile) = profile_now.as_ref() {
                                "{age_label(profile.computed_at, now_secs())}"
                            }
                        }
                        button {
                            id: "schema-diagram-profile",
                            r#type: "button",
                            aria_label: "Refresh relations",
                            title: "Run the profiling queries again",
                            class: "flex h-6 w-6 items-center justify-center rounded-[5px] text-fg-faint transition hover:text-fg disabled:cursor-default",
                            disabled: profiling(),
                            onclick: move |_| refresh_profile(&session, projects, &profile_project, profile_snapshot.clone(), settings.read().query_timeout(), toast),
                            IconRefresh { class: if profiling() { "h-3.5 w-3.5 animate-spin" } else { "h-3.5 w-3.5" } }
                        }
                    }
                }
                div { class: "{TOOL_GROUP} px-1",
                    button {
                        r#type: "button",
                        class: ICON_BUTTON,
                        aria_label: "Auto-layout",
                        title: "Auto-layout",
                        onclick: move |_| {
                            if view.peek().is_some() {
                                view.with_mut(|view| {
                                    if let Some(view) = view {
                                        let keys: HashSet<String> = view.tables.iter().cloned().collect();
                                        view.layout = DiagramLayout::auto(&crate::db::schema_graph::subset(&relayout_snapshot, &keys));
                                    }
                                });
                            } else {
                                layout.with_mut(|layout| *layout = layout.relayout(&relayout_snapshot));
                                if let Err(error) = session.save_layout() {
                                    toast.warning(error);
                                }
                            }
                            fit_requested.set(true);
                        },
                        ToolIcon { path: LAYOUT_ICON }
                    }
                    span { class: "h-4 w-px bg-border" }
                    button {
                        r#type: "button",
                        class: ICON_BUTTON,
                        aria_label: "Fit to view",
                        title: "Fit to view",
                        onclick: move |_| fit_requested.set(true),
                        ToolIcon { path: FIT_ICON }
                    }
                    span { class: "h-4 w-px bg-border" }
                    button {
                        r#type: "button",
                        class: ICON_BUTTON,
                        aria_label: "Zoom out",
                        title: "Zoom out",
                        onclick: move |_| zoom_by(1.0 / ZOOM_STEP),
                        ToolIcon { path: "M5 12h14" }
                    }
                    span {
                        id: "schema-diagram-zoom",
                        class: "w-11 text-center font-mono text-[11px] text-fg-muted",
                        "{zoom_percent}%"
                    }
                    button {
                        r#type: "button",
                        class: ICON_BUTTON,
                        aria_label: "Zoom in",
                        title: "Zoom in",
                        onclick: move |_| zoom_by(ZOOM_STEP),
                        ToolIcon { path: "M12 5v14M5 12h14" }
                    }
                }
            }
            if let Some(active) = active_view.as_ref() {
                div {
                    id: "schema-diagram-view",
                    class: "flex flex-shrink-0 flex-wrap items-center gap-2 border-b border-border bg-surface px-3 py-2 text-xs",
                    span { class: "font-medium text-fg",
                        if let Some(name) = active.saved_as.as_ref() { "{name}" } else { "View" }
                    }
                    if !active.caption.is_empty() {
                        span { id: "schema-diagram-caption", class: "text-fg-muted", "{active.caption}" }
                    }
                    span { class: "text-fg-faint", "{active.tables.len()} tables" }
                    div { class: "flex-1" }
                    if active.saved_as.is_none() {
                        input {
                            id: "schema-diagram-view-name",
                            r#type: "text",
                            placeholder: "View name",
                            class: "h-7 w-40 rounded-[6px] border border-border bg-bg px-2 text-xs text-fg outline-none placeholder:text-fg-faint",
                            value: "{view_name}",
                            oninput: move |event| view_name.set(event.value()),
                        }
                        button {
                            r#type: "button",
                            class: TOOL_BUTTON,
                            aria_label: "Save view",
                            onclick: move |_| {
                                match session.save_view(&view_name()) {
                                    Ok(()) => view_name.set(String::new()),
                                    Err(error) => toast.warning(error),
                                }
                            },
                            "Save view"
                        }
                    } else {
                        {
                            let name = active.saved_as.clone().unwrap_or_default();
                            rsx! {
                                button {
                                    r#type: "button",
                                    class: TOOL_BUTTON,
                                    aria_label: "Delete view",
                                    onclick: move |_| {
                                        layout.with_mut(|layout| layout.delete_view(&name));
                                        view.set(None);
                                        fit_requested.set(true);
                                        if let Err(error) = session.save_layout() {
                                            toast.warning(error);
                                        }
                                    },
                                    "Delete view"
                                }
                            }
                        }
                    }
                    button {
                        r#type: "button",
                        class: TOOL_BUTTON,
                        aria_label: "Exit view",
                        onclick: move |_| {
                            view.set(None);
                            fit_requested.set(true);
                        },
                        "Exit view"
                    }
                }
            }
            if let Some(path) = path.as_ref() {
                {
                    let sql = path.sql.clone();
                    let route = path.tables.iter().map(|t| short_table(t)).collect::<Vec<_>>().join(" → ");
                    rsx! {
                        div {
                            id: "schema-diagram-join-path",
                            class: "flex flex-shrink-0 items-start gap-3 border-b border-border bg-surface px-3 py-2 text-xs",
                            div { class: "min-w-0 flex-1",
                                p { class: "text-fg",
                                    span { class: "mr-2 font-medium text-success", "Join path" }
                                    "{route}"
                                }
                                pre { class: "mt-1 overflow-x-auto font-mono text-[11px] text-fg-muted", "{path.sql}" }
                            }
                            button {
                                r#type: "button",
                                class: TOOL_BUTTON,
                                aria_label: "Copy join SQL",
                                onclick: move |_| copy_to_clipboard(sql.clone(), toast),
                                "Copy"
                            }
                            button {
                                r#type: "button",
                                class: TOOL_BUTTON,
                                aria_label: "Dismiss join path",
                                onclick: move |_| join_path.set(None),
                                "Dismiss"
                            }
                        }
                    }
                }
            }
            div { class: "flex min-h-0 flex-1",
                div {
                    id: "schema-diagram",
                    class: if drag().is_some() { "relative min-h-0 min-w-0 flex-1 cursor-grabbing select-none overflow-hidden bg-bg" } else { "relative min-h-0 min-w-0 flex-1 cursor-default select-none overflow-hidden bg-bg" },
                    style: "background-image: radial-gradient(var(--color-border) 1px, transparent 1px); background-size: {grid}px {grid}px; background-position: {pan_now.x}px {pan_now.y}px;",
                    onmounted: move |event| {
                        mounted.set(Some(event.data()));
                        measure();
                    },
                    onresize: move |_| measure(),
                    onmousedown: move |event| {
                        if event.trigger_button() != Some(MouseButton::Primary) {
                            return;
                        }
                        let at = client_point(event.client_coordinates());
                        if event.modifiers().shift() {
                            drag.set(Some(Drag::Lasso { start: at, current: at }));
                        } else {
                            drag.set(Some(Drag::Pan { start: at, origin: pan(), moved: false }));
                        }
                    },
                    onmousemove: move |event| {
                        let Some(current) = drag() else {
                            return;
                        };
                        let at = client_point(event.client_coordinates());
                        match current {
                            Drag::Card { key, start, origin, moved, shift } => {
                                let (dx, dy) = (at.x - start.x, at.y - start.y);
                                let moved = moved || dx.hypot(dy) > CLICK_SLOP;
                                if moved {
                                    place(&key, Point {
                                        x: origin.x + dx / zoom(),
                                        y: origin.y + dy / zoom(),
                                    });
                                }
                                drag.set(Some(Drag::Card { key, start, origin, moved, shift }));
                            }
                            Drag::Pan { start, origin, moved } => {
                                let (dx, dy) = (at.x - start.x, at.y - start.y);
                                let moved = moved || dx.hypot(dy) > CLICK_SLOP;
                                pan.set(Point { x: origin.x + dx, y: origin.y + dy });
                                drag.set(Some(Drag::Pan { start, origin, moved }));
                            }
                            Drag::Lasso { start, .. } => {
                                drag.set(Some(Drag::Lasso { start, current: at }));
                            }
                        }
                    },
                    onmouseup: move |_| end_drag(),
                    onmouseleave: move |_| end_drag_on_leave(),
                    oncontextmenu: move |event| {
                        event.prevent_default();
                        let tables = selection();
                        if !tables.is_empty() {
                            let at = client_point(event.client_coordinates());
                            menu.set(Some(ContextMenu { x: at.x, y: at.y, tables }));
                        }
                    },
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
                        for region in regions.iter() {
                            {
                                let style = GROUP_STYLES[region.index % GROUP_STYLES.len()];
                                let editing = renaming().filter(|(from, _)| *from == region.name);
                                let name = region.name.clone();
                                rsx! {
                                    div {
                                        key: "group-{region.name}",
                                        "data-group": "{region.name}",
                                        class: "absolute rounded-[10px] border border-dashed {style}",
                                        style: "left: {region.x}px; top: {region.y}px; width: {region.width}px; height: {region.height}px;",
                                        if let Some((from, draft)) = editing {
                                            input {
                                                class: "group-rename m-1 h-6 rounded-[4px] border border-border bg-bg px-2 text-xs text-fg outline-none",
                                                value: "{draft}",
                                                autofocus: true,
                                                onmousedown: move |event| event.stop_propagation(),
                                                oninput: move |event| renaming.set(Some((from.clone(), event.value()))),
                                                onkeydown: move |event| {
                                                    match event.key() {
                                                        Key::Enter => {
                                                            if let Some((from, to)) = renaming() {
                                                                if layout.with_mut(|layout| layout.rename_group(&from, &to)) {
                                                                    if let Err(error) = session.save_layout() {
                                                                        toast.warning(error);
                                                                    }
                                                                }
                                                            }
                                                            renaming.set(None);
                                                        }
                                                        Key::Escape => renaming.set(None),
                                                        _ => {}
                                                    }
                                                },
                                            }
                                        } else {
                                            div {
                                                class: "group-label px-3 text-xs font-medium",
                                                style: "height: {GROUP_LABEL_HEIGHT}px; line-height: {GROUP_LABEL_HEIGHT}px;",
                                                title: "Double-click to rename",
                                                ondoubleclick: move |event| {
                                                    event.stop_propagation();
                                                    renaming.set(Some((name.clone(), name.clone())));
                                                },
                                                "{region.name}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        svg {
                            class: "pointer-events-none absolute left-0 top-0 overflow-visible",
                            width: "1",
                            height: "1",
                            for edge in edges.iter() {
                                {
                                    let touches_focus = lit(&edge.from_key, &edge.to_key);
                                    let on_path = path_edges.contains(&edge.id);
                                    let filtered_out = !matching.contains(edge.from_key.as_str())
                                        || !matching.contains(edge.to_key.as_str());
                                    let class = if touches_focus {
                                        "stroke-accent"
                                    } else if on_path {
                                        "stroke-success"
                                    } else if focus.is_some() || filtered_out || path.is_some() {
                                        "stroke-border"
                                    } else {
                                        "stroke-fg-faint"
                                    };
                                    let width = if touches_focus || on_path { "2" } else { "1.25" };
                                    let markers = edge_markers(&edge.geometry);
                                    let label = overlay_on
                                        .then(|| profile_now.as_ref().and_then(|p| p.relation(&edge.from_key, &edge.key_name)))
                                        .flatten()
                                        .map(crate::db::profile::RelationProfile::label);
                                    let mid = Point {
                                        x: f64::midpoint(edge.geometry.from.x, edge.geometry.to.x),
                                        y: f64::midpoint(edge.geometry.from.y, edge.geometry.to.y) - 6.0,
                                    };
                                    rsx! {
                                        g {
                                            key: "{edge.id}",
                                            "data-edge": "{edge.id}",
                                            "data-from": "{edge.from_key}",
                                            "data-to": "{edge.to_key}",
                                            "data-path": on_path,
                                            class: "{class}",
                                            fill: "none",
                                            stroke_width: "{width}",
                                            stroke_linecap: "round",
                                            path { d: "{edge.geometry.path}" }
                                            path { d: "{markers}" }
                                            if let Some(label) = label {
                                                text {
                                                    class: "fill-fg-muted",
                                                    "data-cardinality": "{label}",
                                                    stroke: "none",
                                                    x: "{mid.x}",
                                                    y: "{mid.y}",
                                                    text_anchor: "middle",
                                                    font_size: "10",
                                                    "{label}"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        for (key, schema_name, table, position) in placed.iter().copied() {
                            {
                                let is_selected = selected.contains(key);
                                let notes_open = notes_for.read().as_ref() == Some(key);
                                let emphasis = if (focus.as_ref() == Some(key) || notes_open) && !is_selected {
                                    Emphasis::Focus
                                } else if is_selected {
                                    Emphasis::Selected
                                } else if path_tables.contains(key.as_str()) {
                                    Emphasis::Path
                                } else if neighbours.contains(key) {
                                    Emphasis::Neighbour
                                } else {
                                    Emphasis::Normal
                                };
                                let dimmed = match &focus {
                                    Some(f) => f != key && !neighbours.contains(key) && !is_selected,
                                    None if path.is_some() => !path_tables.contains(key.as_str()),
                                    None => !matching.contains(key.as_str()),
                                };
                                let opacity = if dimmed { "opacity-35" } else { "" };
                                let height = card_height(table.columns.len());
                                let card_key = key.clone();
                                let enter_key = key.clone();
                                let menu_key = key.clone();
                                let notes_key = key.clone();
                                let rows = table.approx_row_count.map(format_row_estimate);
                                let note_count = notes_now.for_table(key).count();
                                rsx! {
                                    div {
                                        key: "{key}",
                                        "data-table": "{key}",
                                        "data-selected": is_selected,
                                        "data-path": path_tables.contains(key.as_str()),
                                        class: "group/card absolute rounded-[6px] border bg-surface transition-[opacity,border-color] {card_class(emphasis)} {opacity}",
                                        style: "left: {position.x}px; top: {position.y}px; width: {CARD_WIDTH}px; height: {height}px;",
                                        onmousedown: move |event| {
                                            event.stop_propagation();
                                            if event.trigger_button() == Some(MouseButton::Primary) {
                                                drag.set(Some(Drag::Card {
                                                    key: card_key.clone(),
                                                    start: client_point(event.client_coordinates()),
                                                    origin: position,
                                                    moved: false,
                                                    shift: event.modifiers().shift(),
                                                }));
                                            }
                                        },
                                        oncontextmenu: move |event| {
                                            event.prevent_default();
                                            event.stop_propagation();
                                            if !selection.peek().contains(&menu_key) {
                                                selection.set(vec![menu_key.clone()]);
                                            }
                                            let at = client_point(event.client_coordinates());
                                            menu.set(Some(ContextMenu { x: at.x, y: at.y, tables: selection() }));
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
                                                    let target = format!("{key}.{}", column.name);
                                                    let column_note = notes_now.notes.iter().find(|n| n.target == target).map(|n| n.text.clone());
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
                                                            if let Some(text) = column_note {
                                                                span { class: "column-note flex-none text-accent", title: "{text}", "•" }
                                                            }
                                                            span { class: "ml-auto min-w-0 truncate text-fg-faint", "{column.data_type}" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        NoteIndicator {
                                            table: short_table(key).to_string(),
                                            count: note_count,
                                            on_open: move |first: bool| {
                                                notes_for.set(Some(notes_key.clone()));
                                                compose.set(first);
                                            },
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some((left, top, width, height)) = lasso_rect {
                        div {
                            id: "schema-diagram-lasso",
                            class: "pointer-events-none absolute rounded-[2px] border border-accent bg-accent/10",
                            style: "left: {left}px; top: {top}px; width: {width}px; height: {height}px;",
                        }
                    }
                }
                if let Some(key) = notes_for() {
                    NotesPanel {
                        key: "{key}",
                        table_key: key,
                        compose,
                        on_close: move |()| notes_for.set(None),
                    }
                }
            }
        }
        if let Some(open) = menu() {
            SelectionMenu {
                menu: open,
                snapshot: snapshot.clone(),
                on_close: move |()| menu.set(None),
                on_ask: move |request: AskRequest| ask.set(Some(request)),
                on_notes: move |key: String| notes_for.set(Some(key)),
            }
        }
    }
}

/// The right-click menu for the selected tables (#212, #214, #217, #218).
#[component]
fn SelectionMenu(
    menu: ContextMenu,
    snapshot: SchemaSnapshot,
    on_close: EventHandler<()>,
    on_ask: EventHandler<AskRequest>,
    on_notes: EventHandler<String>,
) -> Element {
    let session = use_diagram();
    let mut layout = session.layout;
    let mut new_group = use_signal(|| None::<String>);
    let mut question = use_signal(String::new);
    let mut height = use_signal(|| 0.0_f64);
    let mut toast = use_toast();
    let groups: Vec<String> = layout
        .read()
        .groups
        .iter()
        .map(|g| g.name.clone())
        .collect();
    let grouped = menu
        .tables
        .iter()
        .any(|key| layout.read().group_of(key).is_some());
    let count = menu.tables.len();
    let heading = if count == 1 {
        "1 table selected".to_string()
    } else {
        format!("{count} tables selected")
    };
    let names = menu
        .tables
        .iter()
        .map(|key| short_table(key))
        .collect::<Vec<_>>()
        .join(" · ");
    let first = menu.tables.first().cloned().unwrap_or_default();
    let tables = menu.tables.clone();
    let ask_tables = menu.tables.clone();
    let view_tables = menu.tables.clone();
    let remove_tables = menu.tables.clone();
    let group_tables = menu.tables.clone();
    let move_tables = menu.tables.clone();
    let view_snapshot = snapshot.clone();
    let group_snapshot = snapshot.clone();
    let move_to = move |tables: &[String], name: &str, snapshot: &SchemaSnapshot| {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        layout.with_mut(|layout| {
            layout.move_to_group(tables, name);
            *layout = layout.relayout(snapshot);
        });
        let mut fit = session.fit_requested;
        fit.set(true);
        if let Err(error) = session.save_layout() {
            toast.warning(error);
        }
    };
    let mut move_new = move_to;
    let ask = move || {
        let text = question.peek().trim().to_string();
        if text.is_empty() {
            return;
        }
        on_ask.call(AskRequest {
            prompt: text,
            tables: ask_tables.clone(),
        });
        on_close.call(());
    };
    let ask_on_click = ask.clone();

    rsx! {
        div {
            id: "schema-diagram-menu",
            class: "fixed z-50 w-80 overflow-y-auto rounded-[10px] border border-border bg-surface shadow-xl",
            // Kept inside the window: moved left and up when it would run
            // off an edge, and scrolls when taller than the window. 20rem is
            // `w-80`.
            style: "left: max(8px, min({menu.x}px, calc(100vw - 20rem - 8px))); top: max(8px, min({menu.y}px, calc(100vh - {height}px - 8px))); max-height: calc(100vh - 16px);",
            onresize: move |event| {
                if let Ok(size) = event.data().get_border_box_size() {
                    height.set(size.height);
                }
            },
            onclick: move |event| event.stop_propagation(),
            onmousedown: move |event| event.stop_propagation(),
            div { class: "border-b border-border px-4 pb-2.5 pt-3",
                p { class: MENU_HEADING, "{heading}" }
                p { class: "mt-1 truncate text-xs text-fg", title: "{names}", "{names}" }
            }
            div { class: "border-b border-border p-3",
                div { class: "flex h-9 items-center gap-2 rounded-[8px] border border-border bg-bg pl-2.5 pr-1.5 focus-within:border-accent/60",
                    HexagonMark { class: "h-4 w-4 flex-none text-accent" }
                    input {
                        id: "schema-diagram-ask",
                        class: "min-w-0 flex-1 bg-transparent text-xs text-fg outline-none placeholder:text-fg-faint",
                        placeholder: "Ask kade about these tables…",
                        autofocus: true,
                        value: "{question}",
                        oninput: move |event| question.set(event.value()),
                        onkeydown: move |event| match event.key() {
                            Key::Enter => ask(),
                            Key::Escape => on_close.call(()),
                            _ => {}
                        },
                    }
                    button {
                        r#type: "button",
                        aria_label: "Ask kade",
                        class: "flex h-6 w-6 flex-none items-center justify-center rounded-[5px] border border-border text-[11px] text-fg-faint transition hover:text-fg",
                        onclick: move |_| ask_on_click(),
                        "↵"
                    }
                }
                p { class: "{MENU_HEADING} mt-3 px-1", "Suggested" }
                for (label, prompt) in ASK_PRESETS {
                    {
                        let tables = tables.clone();
                        rsx! {
                            button {
                                r#type: "button",
                                class: MENU_ITEM,
                                onclick: move |_| {
                                    on_ask.call(AskRequest { prompt: prompt.to_string(), tables: tables.clone() });
                                    on_close.call(());
                                },
                                PresetIcon { label }
                                "{label}"
                            }
                        }
                    }
                }
            }
            div { class: "border-b border-border p-1.5",
                button {
                    r#type: "button",
                    class: MENU_ITEM,
                    onclick: move |_| {
                        session.open_view(view_tables.clone(), String::new(), None, Some(&view_snapshot));
                        on_close.call(());
                    },
                    IconEyeOpen { class: MENU_ICON }
                    "Show only these"
                }
                if count == 1 {
                    button {
                        r#type: "button",
                        class: MENU_ITEM,
                        onclick: move |_| {
                            on_notes.call(first.clone());
                            on_close.call(());
                        },
                        IconPencil { class: MENU_ICON }
                        "Notes…"
                    }
                }
            }
            div { class: "p-1.5",
                p { class: "{MENU_HEADING} px-2.5 pb-1 pt-1.5", "Move to group" }
                for name in groups.iter() {
                    {
                        let name = name.clone();
                        let tables = move_tables.clone();
                        let snapshot = group_snapshot.clone();
                        let mut move_to = move_to;
                        rsx! {
                            button {
                                r#type: "button",
                                class: MENU_ITEM,
                                onclick: move |_| {
                                    move_to(&tables, &name, &snapshot);
                                    on_close.call(());
                                },
                                span { class: "{MENU_ICON} flex items-center justify-center",
                                    span { class: "h-2 w-2 rounded-full bg-fg-faint" }
                                }
                                "{name}"
                            }
                        }
                    }
                }
                if let Some(draft) = new_group() {
                    input {
                        id: "schema-diagram-new-group",
                        class: "m-1 h-8 w-[calc(100%-0.5rem)] rounded-[6px] border border-border bg-bg px-2.5 text-xs text-fg outline-none placeholder:text-fg-faint focus:border-accent/60",
                        placeholder: "Group name, then Enter",
                        autofocus: true,
                        value: "{draft}",
                        oninput: move |event| new_group.set(Some(event.value())),
                        onkeydown: move |event| {
                            match event.key() {
                                Key::Enter => {
                                    move_new(&group_tables, &new_group().unwrap_or_default(), &snapshot);
                                    on_close.call(());
                                }
                                Key::Escape => on_close.call(()),
                                _ => {}
                            }
                        },
                    }
                } else {
                    button {
                        r#type: "button",
                        class: MENU_ITEM,
                        onclick: move |_| new_group.set(Some(String::new())),
                        ToolIcon { class: MENU_ICON, path: "M12 5v14M5 12h14" }
                        "New group…"
                    }
                }
                if grouped {
                    button {
                        r#type: "button",
                        class: MENU_ITEM,
                        onclick: move |_| {
                            layout.with_mut(|layout| {
                                for group in &mut layout.groups {
                                    group.tables.retain(|t| !remove_tables.contains(t));
                                }
                                layout.groups.retain(|g| !g.tables.is_empty());
                            });
                            if let Err(error) = session.save_layout() {
                                toast.warning(error);
                            }
                            on_close.call(());
                        },
                        ToolIcon { class: MENU_ICON, path: "M5 12h14" }
                        "Remove from group"
                    }
                }
            }
        }
    }
}

/// The icon in front of a suggested question, picked by its label.
#[component]
fn PresetIcon(label: &'static str) -> Element {
    match label {
        "Explain how these relate" => rsx! {
            ToolIcon { class: MENU_ICON, path: "M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7" }
        },
        "Write a query joining these" => rsx! {
            IconCodeBrackets { class: MENU_ICON }
        },
        "What's missing or odd here?" => rsx! {
            ToolIcon { class: MENU_ICON, path: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 8v4.5M12 16h.01" }
        },
        _ => rsx! {
            ToolIcon { class: MENU_ICON, path: "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM4 9h16M9 9v11" }
        },
    }
}

/// A stroked 24×24 icon for a menu item or toolbar button.
#[component]
fn ToolIcon(
    path: &'static str,
    #[props(default = "h-4 w-4 flex-none".to_string())] class: String,
) -> Element {
    rsx! {
        svg {
            class: class,
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.75",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: path }
        }
    }
}

/// A table card's note marker, in its top-right corner (#218): the count
/// when it has notes, or a faint "+" while the card is hovered when it
/// doesn't. `on_open` gets whether this is the first note (focus the
/// composer).
#[component]
fn NoteIndicator(table: String, count: usize, on_open: EventHandler<bool>) -> Element {
    let open = move |event: MouseEvent, first: bool| {
        event.stop_propagation();
        on_open.call(first);
    };
    rsx! {
        div {
            class: "group/note absolute -right-2 -top-2 z-10",
            onmousedown: move |event| event.stop_propagation(),
            if count > 0 {
                button {
                    r#type: "button",
                    class: "note-badge flex h-5 min-w-5 items-center justify-center gap-0.5 rounded-[5px] bg-accent px-1 font-mono text-[10px] font-medium text-bg shadow",
                    aria_label: "Notes on {table}",
                    onclick: move |event| open(event, false),
                    ToolIcon { path: NOTE_ICON, class: "h-3 w-3" }
                    "{count}"
                }
                span {
                    class: "pointer-events-none absolute right-0 top-6 hidden whitespace-nowrap rounded-[4px] border border-border bg-surface px-1.5 py-0.5 font-mono text-[10px] text-fg-muted shadow group-hover/note:block",
                    if count == 1 { "1 note · click to view" } else { "{count} notes · click to view" }
                }
            } else {
                button {
                    r#type: "button",
                    class: "note-ghost hidden h-5 w-5 items-center justify-center rounded-[5px] border border-dashed border-fg-faint bg-surface text-xs text-fg-faint transition hover:text-fg group-hover/card:flex",
                    aria_label: "Add a note to {table}",
                    onclick: move |event| open(event, true),
                    "+"
                }
            }
        }
    }
}

/// The right-hand panel for one table (#218): its notes, newest first,
/// with a composer at the bottom. Built from labelled sections so a later
/// feature can add its own under the notes.
#[component]
fn NotesPanel(table_key: String, compose: Signal<bool>, on_close: EventHandler<()>) -> Element {
    let session = use_diagram();
    let mut notes = session.notes;
    let mut toast = use_toast();
    let mut draft = use_signal(String::new);
    // The note being edited in place: its index and text.
    let mut editing = use_signal(|| None::<(usize, String)>);
    // The note asking "Delete this note?".
    let mut confirming = use_signal(|| None::<usize>);
    let mut composer = use_signal(|| None::<Rc<MountedData>>);
    let mut compose = compose;
    use_effect(move || {
        if !compose() {
            return;
        }
        if let Some(input) = composer() {
            spawn(async move {
                let _ = input.set_focus(true).await;
            });
            compose.set(false);
        }
    });
    let entries: Vec<(usize, Note)> = notes
        .read()
        .newest_first(&table_key)
        .into_iter()
        .map(|(index, note)| (index, note.clone()))
        .collect();
    let mut save = move || {
        if let Err(error) = session.save_notes() {
            toast.warning(error);
        }
    };
    let mut commit = move || {
        let Some((index, text)) = editing.peek().clone() else {
            return;
        };
        editing.set(None);
        notes.with_mut(|notes| notes.edit(index, &text));
        save();
    };
    let add_key = table_key.clone();
    let mut add = move || {
        let text = draft.peek().trim().to_string();
        if text.is_empty() {
            return;
        }
        notes.with_mut(|notes| {
            notes.add(Note {
                target: add_key.clone(),
                text,
                author: NoteAuthor::User,
                created_at: now_secs(),
            });
        });
        draft.set(String::new());
        save();
    };
    let now = now_secs();

    rsx! {
        aside {
            id: "schema-diagram-side",
            class: "flex w-[260px] flex-none flex-col border-l border-border bg-surface",
            div { class: "flex h-11 flex-none items-center gap-2 border-b border-border px-3",
                ToolIcon { path: TABLE_ICON, class: "h-3.5 w-3.5 flex-none text-fg-muted" }
                span { id: "schema-diagram-side-title", class: "min-w-0 flex-1 truncate font-mono text-xs font-medium text-fg",
                    "{short_table(&table_key)}"
                }
                button {
                    r#type: "button",
                    aria_label: "Close notes",
                    class: "flex h-6 w-6 flex-none items-center justify-center rounded-[5px] text-fg-faint transition hover:bg-bg hover:text-fg",
                    onclick: move |_| on_close.call(()),
                    ToolIcon { path: "M6 6l12 12M18 6 6 18", class: "h-3.5 w-3.5" }
                }
            }
            div { class: "min-h-0 flex-1 overflow-y-auto",
                PanelSection { label: "Notes",
                    if entries.is_empty() {
                        p { class: "text-xs text-fg-faint", "No notes yet." }
                    }
                    for (index, note) in entries {
                        {
                            let mine = note.author == NoteAuthor::User;
                            let column = note.column().map(str::to_string);
                            let age = (note.created_at > 0).then(|| age_label(note.created_at, now));
                            let edit_value = editing.read().as_ref().filter(|(i, _)| *i == index).map(|(_, text)| text.clone());
                            let asking = confirming() == Some(index);
                            let border = if asking {
                                "border-error-border"
                            } else if edit_value.is_some() {
                                "border-accent"
                            } else {
                                "border-border"
                            };
                            let text = note.text.clone();
                            rsx! {
                                div {
                                    key: "{index}",
                                    class: "group/notecard note-card rounded-[8px] border bg-bg px-3 py-2.5 {border}",
                                    "data-author": if mine { "user" } else { "agent" },
                                    if asking {
                                        p { class: "text-xs text-fg", "Delete this note?" }
                                        div { class: "mt-2 flex justify-end gap-1.5",
                                            button {
                                                r#type: "button",
                                                class: "rounded-[5px] px-2 py-1 text-[11px] text-fg-muted transition hover:bg-surface hover:text-fg",
                                                onclick: move |_| confirming.set(None),
                                                "Cancel"
                                            }
                                            button {
                                                r#type: "button",
                                                class: "rounded-[5px] border border-error-border px-2 py-1 text-[11px] text-error-text transition hover:bg-error-border/20",
                                                onclick: move |_| {
                                                    confirming.set(None);
                                                    notes.with_mut(|notes| notes.delete(index));
                                                    save();
                                                },
                                                "Delete"
                                            }
                                        }
                                    } else {
                                        div { class: "flex min-w-0 items-center gap-1.5 text-[11px]",
                                            if mine {
                                                span { class: "h-1.5 w-1.5 flex-none rounded-full bg-fg-muted" }
                                                span { class: "font-medium text-fg", "You" }
                                            } else {
                                                HexagonMark { class: "h-3 w-3 flex-none text-accent" }
                                                span { class: "font-medium text-accent", "Agent" }
                                            }
                                            if let Some(column) = column {
                                                span { class: "min-w-0 truncate font-mono text-fg-faint", "· {column}" }
                                            }
                                            if let Some(age) = age {
                                                span { class: "flex-none font-mono text-fg-faint", "· {age}" }
                                            }
                                            button {
                                                r#type: "button",
                                                aria_label: "Delete note",
                                                title: "Delete note",
                                                class: "ml-auto flex h-5 w-5 flex-none items-center justify-center rounded-[4px] text-fg-faint opacity-0 transition hover:text-error-text focus:opacity-100 group-hover/notecard:opacity-100",
                                                onclick: move |_| {
                                                    editing.set(None);
                                                    confirming.set(Some(index));
                                                },
                                                ToolIcon { path: TRASH_ICON, class: "h-3.5 w-3.5" }
                                            }
                                        }
                                        if let Some(value) = edit_value {
                                            textarea {
                                                class: "mt-1.5 block min-h-16 w-full resize-none rounded-[6px] bg-surface p-2 text-xs leading-relaxed text-fg outline-none",
                                                aria_label: "Edit note",
                                                value: "{value}",
                                                onmounted: move |event| {
                                                    spawn(async move {
                                                        let _ = event.data().set_focus(true).await;
                                                    });
                                                },
                                                oninput: move |event| editing.set(Some((index, event.value()))),
                                                onblur: move |_| commit(),
                                                onkeydown: move |event| match event.key() {
                                                    Key::Enter if !event.modifiers().shift() => {
                                                        event.prevent_default();
                                                        commit();
                                                    }
                                                    Key::Escape => editing.set(None),
                                                    _ => {}
                                                },
                                            }
                                        } else {
                                            p {
                                                class: if mine { "note-text mt-1 cursor-text whitespace-pre-wrap text-xs leading-relaxed text-fg" } else { "note-text mt-1 whitespace-pre-wrap text-xs leading-relaxed text-fg" },
                                                title: if mine { "Click to edit; clear it to delete" } else { "Saved by the agent" },
                                                onclick: move |_| {
                                                    if mine {
                                                        editing.set(Some((index, text.clone())));
                                                    }
                                                },
                                                "{note.text}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "flex-none border-t border-border p-3",
                input {
                    id: "schema-diagram-note-input",
                    r#type: "text",
                    placeholder: "Add a note…",
                    class: "h-8 w-full rounded-[6px] border border-border bg-bg px-2.5 text-xs text-fg outline-none placeholder:text-fg-faint focus:border-accent",
                    value: "{draft}",
                    onmounted: move |event| composer.set(Some(event.data())),
                    oninput: move |event| draft.set(event.value()),
                    onkeydown: move |event| {
                        if event.key() == Key::Enter {
                            add();
                        }
                    },
                }
            }
        }
    }
}

/// A labelled section of the diagram's side panel.
#[component]
fn PanelSection(label: &'static str, children: Element) -> Element {
    rsx! {
        section { class: "flex flex-col gap-2 p-3",
            p { class: MENU_HEADING, "{label}" }
            {children}
        }
    }
}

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
    let visible: Vec<(String, &str, &TableInfo)> = crate::state::diagram::tables(&tables).collect();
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
        .filter(|e| {
            focus
                .as_ref()
                .is_some_and(|f| *f == e.from_key || *f == e.to_key)
        })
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
        div {
            class: "mini-diagram flex flex-col overflow-hidden rounded-[8px] border border-border bg-surface",
            div { class: "flex items-center gap-2 border-b border-border px-3 py-2",
                IconDiagram { class: "h-3.5 w-3.5 flex-none text-accent" }
                span { class: "min-w-0 truncate text-xs text-fg",
                    if caption.is_empty() { "Diagram" } else { "{caption}" }
                }
                span { class: "flex-none font-mono text-[11px] text-fg-faint",
                    if count == 1 { "1 table" } else { "{count} tables" }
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
                                let lit = focus.as_ref().is_some_and(|f| *f == edge.from_key || *f == edge.to_key);
                                let class = if lit {
                                    "stroke-accent"
                                } else if focus.is_some() {
                                    "stroke-border"
                                } else {
                                    "stroke-fg-faint"
                                };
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
                                let border = if focus.as_ref() == Some(key) { "border-accent" } else { "border-border" };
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
                                                    let name_class = if lit { "min-w-0 truncate text-accent" } else { "min-w-0 truncate text-fg" };
                                                    rsx! {
                                                        div {
                                                            key: "{column.name}",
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

    #[test]
    fn the_lasso_catches_cards_it_overlaps_in_either_drag_direction() {
        let cards = vec![
            ("a".to_string(), Point { x: 0.0, y: 0.0 }, 100.0),
            ("b".to_string(), Point { x: 400.0, y: 0.0 }, 100.0),
            ("c".to_string(), Point { x: 0.0, y: 300.0 }, 100.0),
        ];
        let caught = cards_in_rect(
            Point { x: 500.0, y: 50.0 },
            Point { x: 200.0, y: -10.0 },
            &cards,
        );
        assert_eq!(caught, ["a", "b"]);
        assert!(cards_in_rect(
            Point { x: 260.0, y: 150.0 },
            Point { x: 300.0, y: 200.0 },
            &cards
        )
        .is_empty());
    }

    #[test]
    fn screen_points_map_back_to_diagram_space() {
        let world = to_world(Point { x: 150.0, y: 70.0 }, Point { x: 50.0, y: 20.0 }, 2.0);
        assert_eq!(world, Point { x: 50.0, y: 25.0 });
    }

    #[test]
    fn ages_read_naturally() {
        assert_eq!(age_label(100, 130), "just now");
        assert_eq!(age_label(0, 300), "5m ago");
        assert_eq!(age_label(0, 7_300), "2h ago");
        assert_eq!(age_label(0, 200_000), "2d ago");
        assert_eq!(age_label(500, 100), "just now");
    }

    #[test]
    fn short_names_leave_out_public() {
        assert_eq!(short_table("public.orders"), "orders");
        assert_eq!(short_table("sales.orders"), "sales.orders");
    }
}
