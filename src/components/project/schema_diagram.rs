use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;

use super::output_canvas::copy_to_clipboard;
use super::schema_tree::format_row_estimate;
use crate::agent::touched::{latest_trail, trail_until, Touched};
use crate::agent::transcript::ChatItem;
use crate::components::{use_toast, IconSearch, ToastState};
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
    TouchedNow,
    Touched,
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
        Emphasis::TouchedNow => "border-steel ring-2 ring-steel/50",
        Emphasis::Touched => "border-steel",
        Emphasis::Neighbour => "border-accent-border",
        Emphasis::Normal => "border-border",
    }
}

/// "just now", "5 min ago", "3 h ago" or "2 d ago".
fn age_label(then: u64, now: u64) -> String {
    let seconds = now.saturating_sub(then);
    match seconds {
        0..60 => "just now".to_string(),
        60..3_600 => format!("{} min ago", seconds / 60),
        3_600..86_400 => format!("{} h ago", seconds / 3_600),
        _ => format!("{} d ago", seconds / 86_400),
    }
}

/// The table part of a short label: no `public.` prefix.
fn short_table(key: &str) -> &str {
    key.strip_prefix("public.").unwrap_or(key)
}

const TOOL_BUTTON: &str = "flex h-7 items-center rounded-[6px] border border-border bg-surface px-2 text-xs text-fg-muted transition hover:text-fg";
const MENU_ITEM: &str = "flex w-full items-center rounded-[4px] px-2 py-1.5 text-left text-xs text-fg transition hover:bg-bg";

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
        .read()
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
    /// The agent transcript, for its trail through the schema (#211).
    agent_items: Vec<ChatItem>,
    agent_running: bool,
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
        mut replay,
        mut ask,
        mut show_call,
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
    let mut notes_for = use_signal(|| None::<String>);
    let mut renaming = use_signal(|| None::<(String, String)>);
    let mut view_name = use_signal(String::new);
    let mut toast = use_toast();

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

    // The agent's trail (#211) and its latest join path (#213).
    let trail = latest_trail(&agent_items, &snapshot);
    let replay_step = replay().filter(|step| *step < trail.len());
    let (touched, touched_now): (Touched, Touched) = trail_until(&trail, replay_step);
    let path = join_path();
    let path_tables: HashSet<&str> = path
        .iter()
        .flat_map(|p| p.tables.iter().map(String::as_str))
        .collect();
    let path_edges: HashSet<String> = path
        .iter()
        .flat_map(|p| p.edges.iter().map(|(owner, key)| format!("{owner}.{key}")))
        .collect();
    let touched_edges: HashSet<String> = touched
        .edges
        .iter()
        .map(|(owner, key)| format!("{owner}.{key}"))
        .collect();
    let touched_now_edges: HashSet<String> = touched_now
        .edges
        .iter()
        .map(|(owner, key)| format!("{owner}.{key}"))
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
    let profile_project = project_id.clone();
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
    let trail_len = trail.len();
    let current_step = replay_step.unwrap_or_else(|| trail_len.saturating_sub(1));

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
                button {
                    id: "schema-diagram-overlay",
                    r#type: "button",
                    class: if overlay_on { "{TOOL_BUTTON} border-accent text-accent" } else { "{TOOL_BUTTON}" },
                    aria_label: "Data overlay",
                    "aria-pressed": overlay_on,
                    title: "Show observed cardinality and data-health badges",
                    onclick: move |_| {
                        if profile.peek().is_some() {
                            let on = !overlay();
                            overlay.set(on);
                        } else {
                            refresh_profile(&session, projects, &profile_project, profile_snapshot.clone(), settings.read().query_timeout(), toast);
                        }
                    },
                    "Overlay"
                }
                if let Some(profile) = profile_now.as_ref() {
                    {
                        let project = project_id;
                        let refresh_snapshot = snapshot.clone();
                        let label = if profiling() {
                            "Profiling…".to_string()
                        } else {
                            format!("Profiled {}", age_label(profile.computed_at, now_secs()))
                        };
                        rsx! {
                            button {
                                id: "schema-diagram-profile",
                                r#type: "button",
                                class: TOOL_BUTTON,
                                aria_label: "Refresh profile",
                                disabled: profiling(),
                                title: "Run the profiling queries again",
                                onclick: move |_| refresh_profile(&session, projects, &project, refresh_snapshot.clone(), settings.read().query_timeout(), toast),
                                "{label}"
                            }
                        }
                    }
                } else if profiling() {
                    span { class: "text-xs text-fg-faint", "Profiling…" }
                }
                button {
                    r#type: "button",
                    class: TOOL_BUTTON,
                    aria_label: "Auto-layout",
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
                                let touches_focus = focus
                                    .as_ref()
                                    .is_some_and(|f| *f == edge.from_key || *f == edge.to_key);
                                let on_path = path_edges.contains(&edge.id);
                                let touched_here = touched_now_edges.contains(&edge.id);
                                let touched_any = touched_edges.contains(&edge.id);
                                let filtered_out = !matching.contains(edge.from_key.as_str())
                                    || !matching.contains(edge.to_key.as_str());
                                let class = if touches_focus {
                                    "stroke-accent"
                                } else if on_path {
                                    "stroke-success"
                                } else if touched_here {
                                    "stroke-steel animate-pulse"
                                } else if touched_any {
                                    "stroke-steel"
                                } else if focus.is_some() || filtered_out || path.is_some() {
                                    "stroke-border"
                                } else {
                                    "stroke-fg-faint"
                                };
                                let width = if touches_focus || on_path || touched_here { "2" } else { "1.25" };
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
                                        "data-touched": touched_any,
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
                            let emphasis = if focus.as_ref() == Some(key) && !is_selected {
                                Emphasis::Focus
                            } else if is_selected {
                                Emphasis::Selected
                            } else if path_tables.contains(key.as_str()) {
                                Emphasis::Path
                            } else if touched_now.tables.contains(key) {
                                Emphasis::TouchedNow
                            } else if touched.tables.contains(key) {
                                Emphasis::Touched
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
                            let issues: Vec<String> = if overlay_on {
                                profile_now.as_ref().map(|p| p.issues_for(key).map(crate::db::profile::HealthIssue::describe).collect()).unwrap_or_default()
                            } else {
                                Vec::new()
                            };
                            let issue_title = issues.join("\n");
                            let touched_state = if touched_now.tables.contains(key) {
                                "current"
                            } else if touched.tables.contains(key) {
                                "true"
                            } else {
                                "false"
                            };
                            rsx! {
                                div {
                                    key: "{key}",
                                    "data-table": "{key}",
                                    "data-selected": is_selected,
                                    "data-path": path_tables.contains(key.as_str()),
                                    "data-touched": "{touched_state}",
                                    class: "absolute overflow-hidden rounded-[6px] border bg-surface transition-[opacity,border-color] {card_class(emphasis)} {opacity}",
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
                                        if !issues.is_empty() {
                                            span {
                                                class: "health-badge flex-none rounded-[4px] border border-error-border px-1 text-[10px] text-error-text",
                                                title: "{issue_title}",
                                                "⚠ {issues.len()}"
                                            }
                                        }
                                        if note_count > 0 {
                                            button {
                                                r#type: "button",
                                                class: "note-badge flex-none rounded-[4px] border border-accent-border px-1 text-[10px] text-accent",
                                                title: "Notes",
                                                onmousedown: move |event| event.stop_propagation(),
                                                onclick: move |event| {
                                                    event.stop_propagation();
                                                    notes_for.set(Some(notes_key.clone()));
                                                },
                                                "✎ {note_count}"
                                            }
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
                                                let column_issue = if overlay_on {
                                                    profile_now.as_ref().and_then(|p| {
                                                        p.issues_for(key)
                                                            .find(|i| i.column.as_deref() == Some(column.name.as_str()))
                                                            .map(crate::db::profile::HealthIssue::describe)
                                                    })
                                                } else {
                                                    None
                                                };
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
                                                        if let Some(text) = column_issue {
                                                            span { class: "column-issue flex-none text-error-text", title: "{text}", "⚠" }
                                                        }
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
                if let Some((left, top, width, height)) = lasso_rect {
                    div {
                        id: "schema-diagram-lasso",
                        class: "pointer-events-none absolute rounded-[2px] border border-accent bg-accent/10",
                        style: "left: {left}px; top: {top}px; width: {width}px; height: {height}px;",
                    }
                }
                if trail_len > 0 {
                    div {
                        id: "schema-diagram-trail",
                        class: "absolute bottom-3 left-3 right-3 flex flex-wrap items-center gap-1.5 rounded-[6px] border border-border bg-surface/95 px-2 py-1.5 text-xs shadow-lg",
                        onmousedown: move |event| event.stop_propagation(),
                        span { class: "mr-1 font-medium text-steel",
                            if agent_running { "Agent is looking at" } else { "Agent trail" }
                        }
                        if !agent_running {
                            button {
                                r#type: "button",
                                class: "{TOOL_BUTTON} h-6",
                                aria_label: "Previous step",
                                disabled: current_step == 0,
                                onclick: move |_| replay.set(Some(current_step.saturating_sub(1))),
                                "◀"
                            }
                            span { class: "text-fg-faint", "{current_step + 1}/{trail_len}" }
                            button {
                                r#type: "button",
                                class: "{TOOL_BUTTON} h-6",
                                aria_label: "Next step",
                                disabled: current_step + 1 >= trail_len,
                                onclick: move |_| replay.set(Some((current_step + 1).min(trail_len - 1))),
                                "▶"
                            }
                        }
                        for (index, step) in trail.iter().enumerate() {
                            {
                                let label = step.touched.tables.iter().map(|t| short_table(t)).collect::<Vec<_>>().join(", ");
                                let active = index == current_step;
                                let call_id = step.call_id.clone();
                                let class = if active {
                                    "trail-step rounded-[4px] border border-steel bg-steel/15 px-1.5 py-0.5 text-fg"
                                } else {
                                    "trail-step rounded-[4px] border border-border px-1.5 py-0.5 text-fg-muted hover:text-fg"
                                };
                                rsx! {
                                    button {
                                        key: "{step.call_id.0}",
                                        r#type: "button",
                                        class: "{class}",
                                        title: "{step.name} — show this call in the Agent tab",
                                        onclick: move |_| {
                                            replay.set(Some(index));
                                            show_call.set(Some(call_id.clone()));
                                        },
                                        "{index + 1}. {label}"
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(key) = notes_for() {
                    NotesPanel { table_key: key, snapshot: snapshot.clone(), on_close: move |()| notes_for.set(None) }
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
    let heading = match menu.tables.as_slice() {
        [only] => short_table(only).to_string(),
        _ => format!("{count} tables"),
    };
    let first = menu.tables.first().cloned().unwrap_or_default();
    let tables = menu.tables.clone();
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

    rsx! {
        div {
            id: "schema-diagram-menu",
            class: "fixed z-50 w-60 rounded-[6px] border border-border bg-surface p-1 shadow-xl",
            style: "left: {menu.x}px; top: {menu.y}px;",
            onclick: move |event| event.stop_propagation(),
            onmousedown: move |event| event.stop_propagation(),
            p { class: "px-2 py-1 text-[10px] uppercase tracking-wide text-fg-faint", "{heading}" }
            for (label, prompt) in ASK_PRESETS {
                {
                    let tables = tables.clone();
                    rsx! {
                        button {
                            r#type: "button",
                            class: MENU_ITEM,
                            onclick: move |_| {
                                on_ask.call(AskRequest { prompt: Some(prompt.to_string()), tables: tables.clone() });
                                on_close.call(());
                            },
                            "{label}"
                        }
                    }
                }
            }
            button {
                r#type: "button",
                class: MENU_ITEM,
                onclick: move |_| {
                    on_ask.call(AskRequest { prompt: None, tables: menu.tables.clone() });
                    on_close.call(());
                },
                "Custom…"
            }
            div { class: "my-1 border-t border-border" }
            button {
                r#type: "button",
                class: MENU_ITEM,
                onclick: move |_| {
                    session.open_view(view_tables.clone(), String::new(), None, Some(&view_snapshot));
                    on_close.call(());
                },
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
                    "Notes…"
                }
            }
            div { class: "my-1 border-t border-border" }
            p { class: "px-2 py-1 text-[10px] uppercase tracking-wide text-fg-faint", "Move to group" }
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
                            "{name}"
                        }
                    }
                }
            }
            if let Some(draft) = new_group() {
                input {
                    id: "schema-diagram-new-group",
                    class: "m-1 h-7 w-[calc(100%-0.5rem)] rounded-[4px] border border-border bg-bg px-2 text-xs text-fg outline-none placeholder:text-fg-faint",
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
                    "Remove from group"
                }
            }
        }
    }
}

/// Notes on one table and its columns, with add, edit and delete (#218).
#[component]
fn NotesPanel(table_key: String, snapshot: SchemaSnapshot, on_close: EventHandler<()>) -> Element {
    let session = use_diagram();
    let mut notes = session.notes;
    let mut toast = use_toast();
    let mut draft = use_signal(String::new);
    let mut column = use_signal(String::new);
    let mut editing = use_signal(|| None::<(usize, String)>);
    let columns: Vec<String> = tables(&snapshot)
        .find(|(key, _, _)| *key == table_key)
        .map(|(_, _, table)| table.columns.iter().map(|c| c.name.clone()).collect())
        .unwrap_or_default();
    let entries: Vec<(usize, Note)> = notes
        .read()
        .for_table(&table_key)
        .map(|(index, note)| (index, note.clone()))
        .collect();
    let mut save = move || {
        if let Err(error) = session.save_notes() {
            toast.warning(error);
        }
    };
    let add_key = table_key.clone();

    rsx! {
        div {
            id: "schema-diagram-notes",
            class: "absolute right-3 top-3 z-40 flex max-h-[calc(100%-1.5rem)] w-80 flex-col rounded-[6px] border border-border bg-surface shadow-xl",
            onmousedown: move |event| event.stop_propagation(),
            onwheel: move |event| event.stop_propagation(),
            div { class: "flex items-center gap-2 border-b border-border px-3 py-2",
                span { class: "min-w-0 flex-1 truncate font-mono text-xs font-medium text-fg", "Notes · {short_table(&table_key)}" }
                button {
                    r#type: "button",
                    class: "text-xs text-fg-muted hover:text-fg",
                    aria_label: "Close notes",
                    onclick: move |_| on_close.call(()),
                    "✕"
                }
            }
            div { class: "flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto p-3",
                if entries.is_empty() {
                    p { class: "text-xs text-fg-faint", "No notes yet. Notes are shared with the agent whenever it reads this table." }
                }
                for (index, note) in entries.into_iter() {
                    {
                        let is_editing = editing().filter(|(i, _)| *i == index);
                        let where_ = note.column().map_or_else(|| "table".to_string(), str::to_string);
                        let author = match note.author {
                            NoteAuthor::User => "you",
                            NoteAuthor::Agent => "agent",
                        };
                        let text = note.text.clone();
                        rsx! {
                            div {
                                key: "{index}",
                                class: "note rounded-[4px] border border-border bg-bg p-2 text-xs",
                                "data-note": "{note.target}",
                                p { class: "mb-1 text-[10px] text-fg-faint", "{where_} · {author}" }
                                if let Some((_, value)) = is_editing {
                                    textarea {
                                        class: "note-edit w-full rounded-[4px] border border-border bg-surface p-1 text-xs text-fg outline-none",
                                        value: "{value}",
                                        oninput: move |event| editing.set(Some((index, event.value()))),
                                    }
                                    div { class: "mt-1 flex gap-2",
                                        button {
                                            r#type: "button",
                                            class: "text-accent hover:underline",
                                            onclick: move |_| {
                                                if let Some((index, value)) = editing() {
                                                    notes.with_mut(|notes| notes.edit(index, &value));
                                                    save();
                                                }
                                                editing.set(None);
                                            },
                                            "Save"
                                        }
                                        button {
                                            r#type: "button",
                                            class: "text-fg-muted hover:underline",
                                            onclick: move |_| editing.set(None),
                                            "Cancel"
                                        }
                                    }
                                } else {
                                    p { class: "note-text whitespace-pre-wrap text-fg", "{note.text}" }
                                    div { class: "mt-1 flex gap-2",
                                        button {
                                            r#type: "button",
                                            class: "text-fg-muted hover:text-fg hover:underline",
                                            aria_label: "Edit note",
                                            onclick: move |_| editing.set(Some((index, text.clone()))),
                                            "Edit"
                                        }
                                        button {
                                            r#type: "button",
                                            class: "text-error-text hover:underline",
                                            aria_label: "Delete note",
                                            onclick: move |_| {
                                                notes.with_mut(|notes| notes.delete(index));
                                                editing.set(None);
                                                save();
                                            },
                                            "Delete"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "flex flex-col gap-2 border-t border-border p-3",
                select {
                    id: "schema-diagram-note-column",
                    aria_label: "Note on",
                    class: "h-7 rounded-[6px] border border-border bg-bg px-2 text-xs text-fg outline-none",
                    onchange: move |event| column.set(event.value()),
                    option { value: "", selected: column().is_empty(), "Whole table" }
                    for name in columns.iter() {
                        option { value: "{name}", selected: column() == *name, "{name}" }
                    }
                }
                textarea {
                    id: "schema-diagram-note-text",
                    placeholder: "e.g. amounts are in cents",
                    class: "h-16 w-full rounded-[6px] border border-border bg-bg p-2 text-xs text-fg outline-none placeholder:text-fg-faint",
                    value: "{draft}",
                    oninput: move |event| draft.set(event.value()),
                }
                button {
                    r#type: "button",
                    class: "{TOOL_BUTTON} justify-center",
                    aria_label: "Add note",
                    disabled: draft().trim().is_empty(),
                    onclick: move |_| {
                        let target = if column().is_empty() {
                            add_key.clone()
                        } else {
                            format!("{add_key}.{}", column())
                        };
                        notes.with_mut(|notes| {
                            notes.add(Note { target, text: draft(), author: NoteAuthor::User });
                        });
                        draft.set(String::new());
                        save();
                    },
                    "Add note"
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
        assert_eq!(age_label(0, 300), "5 min ago");
        assert_eq!(age_label(0, 7_300), "2 h ago");
        assert_eq!(age_label(0, 200_000), "2 d ago");
        assert_eq!(age_label(500, 100), "just now");
    }

    #[test]
    fn short_names_leave_out_public() {
        assert_eq!(short_table("public.orders"), "orders");
        assert_eq!(short_table("sales.orders"), "sales.orders");
    }
}
