//! The Diagram tab (#211): every table as a card with its relations drawn
//! between them. Pan and zoom, drag cards, lasso-select, group tables into
//! domains, save views, keep notes, and ask the agent about a selection.

mod edge_line;
mod group_region;
mod icons;
mod join_path_bar;
mod mini;
mod model;
mod note_indicator;
mod notes_panel;
mod selection_menu;
mod style;
mod table_card;
mod toolbar;
mod view_bar;
mod viewport;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;

pub use mini::MiniDiagram;

use edge_line::{label_position, EdgeLine, EdgeStyle};
use group_region::GroupRegionBox;
use join_path_bar::JoinPathBar;
use model::{build_edges, edge_markers, lit_columns, matches_filter, neighbours, Highlight};
use notes_panel::NotesPanel;
use selection_menu::{ContextMenu, SelectionMenu};
use table_card::{CardHandles, TableCard};
use toolbar::DiagramToolbar;
use view_bar::ViewBar;
use viewport::{
    cards_in_rect, clamp_zoom, client_point, fit_view, has_moved, lasso_rect, to_world,
    wheel_zoom_factor, zoom_at, Drag, Viewport, GRID_SIZE,
};

use crate::contexts::toast::{use_toast, ToastState};
use crate::db::profile::{Profile, RelationProfile};
use crate::db::schema::{subset, SchemaSnapshot, TableInfo};
use crate::session::diagram::{toggle, use_diagram, AskRequest, DiagramSession};
use crate::state::diagram::{card_height, Point};
use crate::state::{now_secs, ProjectStateManager, SettingsState};

/// Profiles while the relations overlay is on and there's no profile yet,
/// it's old, or the schema has keys it never looked at (#219).
fn use_auto_profile(
    session: &DiagramSession,
    projects: Signal<ProjectStateManager>,
    settings: Signal<SettingsState>,
    toast: ToastState,
) {
    let DiagramSession {
        overlay,
        synced,
        profiling,
        profile,
        ..
    } = *session;
    let session = *session;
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
            session.refresh_profile(projects, snapshot, timeout, toast);
        }
    });
}

/// Merges a new schema snapshot into the saved layout: kept tables keep
/// their place, new ones are placed, dropped ones go. The schema is a plain
/// prop, so (as in `OutputCanvas`) a change is detected inline against the
/// last snapshot the layout was merged with.
fn sync_layout(session: &DiagramSession, snapshot: &SchemaSnapshot, toast: ToastState) {
    let DiagramSession {
        mut layout,
        mut synced,
        ..
    } = *session;
    if synced.peek().as_ref() == Some(snapshot) {
        return;
    }
    let base = layout.peek().clone();
    let merged = base.merged(snapshot);
    if merged != base {
        layout.set(merged);
        session.save_layout_or_warn(toast);
    }
    synced.set(Some(snapshot.clone()));
}

/// The message shown instead of the diagram when there's no schema.
const fn empty_message(connected: bool, schema_loading: bool) -> &'static str {
    if !connected && !schema_loading {
        "Not connected. Connect to the database to see its schema diagram."
    } else if schema_loading {
        "Loading schema…"
    } else {
        "The schema hasn't been loaded yet. Refresh the schema to draw the diagram."
    }
}

#[component]
pub fn SchemaDiagram(
    connected: bool,
    schema_loading: bool,
    schema: Option<SchemaSnapshot>,
) -> Element {
    let session = use_diagram();
    let DiagramSession {
        mut layout,
        notes,
        profile,
        overlay,
        mut selection,
        mut pan,
        mut zoom,
        mut fit_requested,
        join_path,
        mut view,
        mut ask,
        ..
    } = session;
    let projects = use_context::<Signal<ProjectStateManager>>();
    let settings = use_context::<Signal<SettingsState>>();
    let mut drag = use_signal(|| None::<Drag>);
    let hovered = use_signal(|| None::<String>);
    let filter = use_signal(String::new);
    let schema_filter = use_signal(|| None::<String>);
    let mut viewport = use_signal(|| None::<Viewport>);
    let mut mounted = use_signal(|| None::<Rc<MountedData>>);
    let mut menu = use_signal(|| None::<ContextMenu>);
    // The table whose notes the side panel shows; `compose` focuses its
    // composer (opened from a card's "+").
    let mut notes_for = use_signal(|| None::<String>);
    let compose = use_signal(|| false);
    let renaming = use_signal(|| None::<(String, String)>);
    let view_name = use_signal(String::new);
    let toast = use_toast();

    use_auto_profile(&session, projects, settings, toast);
    if let Some(snapshot) = &schema {
        sync_layout(&session, snapshot, toast);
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
        let message = empty_message(connected, schema_loading);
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
    let visible: Vec<(String, &str, &TableInfo)> = snapshot
        .keyed_tables()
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
    let visible_snapshot = subset(&snapshot, &visible_keys);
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
    let neighbours = focus
        .as_deref()
        .map_or_else(HashSet::new, |focus| neighbours(&edges, focus));
    // Relations between two selected tables are lit like the focus's.
    let between_selected = |from: &String, to: &String| {
        selected.len() > 1 && selected.contains(from) && selected.contains(to)
    };
    let lit = |from: &String, to: &String| {
        focus.as_ref().is_some_and(|f| f == from || f == to) || between_selected(from, to)
    };
    let focus_columns = lit_columns(edges.iter().filter(|e| lit(&e.from_key, &e.to_key)));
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
    let highlight = Highlight {
        focus: focus.as_deref(),
        selected: &selected,
        path_tables: path.is_some().then_some(&path_tables),
        neighbours: &neighbours,
        matching: &matching,
    };

    // The data-health overlay (#219).
    let profile_now: Option<Profile> = profile();
    let overlay_on = overlay() && profile_now.is_some();
    let notes_now = notes.read().clone();

    let pan_now = pan();
    let zoom_now = zoom();
    let grid = GRID_SIZE * zoom_now;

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
                    session.save_layout_or_warn(toast);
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
                let a = to_world(port.relative(start), pan(), zoom());
                let b = to_world(port.relative(current), pan(), zoom());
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

    let lasso = match (drag(), viewport()) {
        (Some(Drag::Lasso { start, current }), Some(port)) => {
            Some(lasso_rect(start, current, port))
        }
        _ => None,
    };
    let card_handles = CardHandles {
        drag,
        selection,
        menu,
        hovered,
        notes_for,
        compose,
    };

    rsx! {
        div {
            class: "relative flex min-h-0 flex-1 flex-col",
            onclick: move |_| menu.set(None),
            DiagramToolbar {
                snapshot: snapshot.clone(),
                filter,
                schema_filter,
                schema_names,
                active_schema,
                show_schema_picker: show_schema_prefix && active_view.is_none(),
                active_view: active_view.clone(),
                viewport,
            }
            if let Some(active) = active_view.clone() {
                ViewBar { active, view_name }
            }
            if let Some(path) = path.clone() {
                JoinPathBar { path }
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
                            drag.set(
                                Some(Drag::Lasso {
                                    start: at,
                                    current: at,
                                }),
                            );
                        } else {
                            drag.set(
                                Some(Drag::Pan {
                                    start: at,
                                    origin: pan(),
                                    moved: false,
                                }),
                            );
                        }
                    },
                    onmousemove: move |event| {
                        let Some(current) = drag() else {
                            return;
                        };
                        let at = client_point(event.client_coordinates());
                        match current {
                            Drag::Card { key, start, origin, moved, shift } => {
                                let moved = has_moved(start, at, moved);
                                if moved {
                                    place(
                                        &key,
                                        Point {
                                            x: origin.x + (at.x - start.x) / zoom(),
                                            y: origin.y + (at.y - start.y) / zoom(),
                                        },
                                    );
                                }
                                drag.set(
                                    Some(Drag::Card {
                                        key,
                                        start,
                                        origin,
                                        moved,
                                        shift,
                                    }),
                                );
                            }
                            Drag::Pan { start, origin, moved } => {
                                let moved = has_moved(start, at, moved);
                                pan.set(Point {
                                    x: origin.x + at.x - start.x,
                                    y: origin.y + at.y - start.y,
                                });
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
                            menu.set(
                                Some(ContextMenu {
                                    x: at.x,
                                    y: at.y,
                                    tables,
                                }),
                            );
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
                            let anchor = view.relative(client_point(event.client_coordinates()));
                            let new_zoom = clamp_zoom(zoom() * wheel_zoom_factor(delta.y));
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
                        for region in regions.into_iter() {
                            GroupRegionBox {
                                key: "group-{region.name}",
                                region,
                                renaming,
                            }
                        }
                        svg {
                            class: "pointer-events-none absolute left-0 top-0 overflow-visible",
                            width: "1",
                            height: "1",
                            for edge in edges.iter() {
                                {
                                    let on_path = path_edges.contains(&edge.id);
                                    let filtered_out = !matching.contains(edge.from_key.as_str())
                                        || !matching.contains(edge.to_key.as_str());
                                    let edge_style = EdgeStyle::pick(
                                        lit(&edge.from_key, &edge.to_key),
                                        on_path,
                                        focus.is_some() || filtered_out || path.is_some(),
                                    );
                                    let label = overlay_on
                                        .then(|| {
                                            profile_now
                                                .as_ref()
                                                .and_then(|p| p.relation(&edge.from_key, &edge.key_name))
                                        })
                                        .flatten()
                                        .map(RelationProfile::label)
                                        .map(|label| (label, label_position(edge.geometry.from, edge.geometry.to)));
                                    rsx! {
                                        EdgeLine {
                                            key: "{edge.id}",
                                            id: edge.id.clone(),
                                            from_key: edge.from_key.clone(),
                                            to_key: edge.to_key.clone(),
                                            path: edge.geometry.path.clone(),
                                            markers: edge_markers(&edge.geometry),
                                            edge_style,
                                            on_path,
                                            label,
                                        }
                                    }
                                }
                            }
                        }
                        for (key, schema_name, table, position) in placed.iter().copied() {
                            TableCard {
                                key: "{key}",
                                table_key: key.clone(),
                                schema_name: schema_name.to_string(),
                                table: table.clone(),
                                position,
                                emphasis: highlight.emphasis(key, notes_for.read().as_ref() == Some(key)),
                                dimmed: highlight.dimmed(key),
                                is_selected: selected.contains(key),
                                on_path: path_tables.contains(key.as_str()),
                                show_schema_prefix,
                                lit_columns: focus_columns
                                    .get(key.as_str())
                                    .map(|columns| columns.iter().map(ToString::to_string).collect())
                                    .unwrap_or_default(),
                                column_notes: column_notes(&notes_now.notes, key),
                                note_count: notes_now.for_table(key).count(),
                                handles: card_handles,
                            }
                        }
                    }
                    if let Some((left, top, width, height)) = lasso {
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

/// Each of `table`'s columns' first note, by column name.
fn column_notes(notes: &[crate::state::notes::Note], table: &str) -> HashMap<String, String> {
    let mut by_column = HashMap::new();
    for note in notes {
        if let Some(column) = note
            .target
            .strip_prefix(table)
            .and_then(|rest| rest.strip_prefix('.'))
        {
            by_column
                .entry(column.to_string())
                .or_insert_with(|| note.text.clone());
        }
    }
    by_column
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::notes::{Note, NoteAuthor};

    fn note(target: &str, text: &str) -> Note {
        Note {
            target: target.into(),
            text: text.into(),
            author: NoteAuthor::User,
            created_at: 0,
        }
    }

    #[test]
    fn each_column_shows_its_first_note() {
        let notes = [
            note("public.orders.total", "in cents"),
            note("public.orders.total", "second"),
            note("public.orders", "table note"),
            note("public.orders_archive.total", "other table"),
        ];
        let by_column = column_notes(&notes, "public.orders");
        assert_eq!(by_column.len(), 1);
        assert_eq!(by_column["total"], "in cents");
    }

    #[test]
    fn the_empty_message_explains_why() {
        assert!(empty_message(false, false).starts_with("Not connected"));
        assert_eq!(empty_message(true, true), "Loading schema…");
        assert!(empty_message(true, false).contains("hasn't been loaded"));
    }
}
