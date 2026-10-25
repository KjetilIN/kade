//! The bar above the diagram: filter, schema and saved-view pickers, the
//! relations overlay switch, and layout and zoom controls.

use std::collections::HashSet;

use dioxus::prelude::*;

use super::icons::{ToolIcon, FIT_ICON, LAYOUT_ICON, MINUS_ICON, PLUS_ICON, RELATIONS_ICON};
use super::model::age_label;
use super::style::{ICON_BUTTON, SWITCH, SWITCH_KNOB, TOOL_GROUP};
use super::viewport::{clamp_zoom, zoom_at, Viewport, ZOOM_STEP};
use crate::components::{IconRefresh, IconSearch};
use crate::contexts::toast::{use_toast, ToastState};
use crate::db::schema::{subset, SchemaSnapshot};
use crate::session::diagram::{use_diagram, ActiveView, DiagramSession};
use crate::state::diagram::DiagramLayout;
use crate::state::{now_secs, ProjectStateManager, SettingsState};

#[component]
pub fn DiagramToolbar(
    snapshot: SchemaSnapshot,
    filter: Signal<String>,
    schema_filter: Signal<Option<String>>,
    schema_names: Vec<String>,
    active_schema: Option<String>,
    /// Whether the schema picker shows (more than one schema, no view).
    show_schema_picker: bool,
    active_view: Option<ActiveView>,
    viewport: Signal<Option<Viewport>>,
) -> Element {
    let session = use_diagram();
    let DiagramSession {
        layout,
        mut overlay,
        profiling,
        profile,
        mut fit_requested,
        mut pan,
        mut zoom,
        ..
    } = session;
    let projects = use_context::<Signal<ProjectStateManager>>();
    let settings = use_context::<Signal<SettingsState>>();
    let toast = use_toast();
    let saved_views = layout.read().views.clone();
    let profile_now = profile();
    let zoom_percent = (zoom() * 100.0).round();
    let view_snapshot = snapshot.clone();
    let profile_snapshot = snapshot.clone();
    let relayout_snapshot = snapshot;

    let mut zoom_by = move |factor: f64| {
        let Some(view) = viewport() else {
            return;
        };
        let new_zoom = clamp_zoom(zoom() * factor);
        pan.set(zoom_at(pan(), zoom(), new_zoom, view.center()));
        zoom.set(new_zoom);
    };

    rsx! {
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
            if show_schema_picker {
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
                            session
                                .open_view(
                                    saved.tables,
                                    saved.caption,
                                    Some(saved.name),
                                    Some(&view_snapshot),
                                );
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
                            selected: active_view.as_ref().and_then(|v| v.saved_as.as_deref())
                                == Some(saved.name.as_str()),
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
                        onclick: move |_| {
                            let timeout = settings.read().query_timeout();
                            session.refresh_profile(projects, profile_snapshot.clone(), timeout, toast);
                        },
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
                        relayout(&session, &relayout_snapshot, toast);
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
                    ToolIcon { path: MINUS_ICON }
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
                    ToolIcon { path: PLUS_ICON }
                }
            }
        }
    }
}

/// Lays out the tables showing again: just the view's own layout while a
/// view is open (never saved), else the saved layout (group-aware).
fn relayout(session: &DiagramSession, snapshot: &SchemaSnapshot, toast: ToastState) {
    let DiagramSession {
        mut view,
        mut layout,
        ..
    } = *session;
    if view.peek().is_some() {
        view.with_mut(|view| {
            if let Some(view) = view {
                let keys: HashSet<String> = view.tables.iter().cloned().collect();
                view.layout = DiagramLayout::auto(&subset(snapshot, &keys));
            }
        });
    } else {
        layout.with_mut(|layout| *layout = layout.relayout(snapshot));
        session.save_layout_or_warn(toast);
    }
}
