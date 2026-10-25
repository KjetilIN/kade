//! The right-click menu for the selected tables: ask the agent about them,
//! narrow the diagram to them, open their notes, or move them between
//! groups.

use dioxus::prelude::*;

use super::icons::{AskPreset, PresetIcon, ToolIcon, MINUS_ICON, PLUS_ICON};
use super::style::{MENU_HEADING, MENU_ICON, MENU_ITEM};
use crate::components::{HexagonMark, IconEyeOpen, IconPencil};
use crate::contexts::toast::use_toast;
use crate::db::schema::{display_table_name, SchemaSnapshot};
use crate::session::diagram::{use_diagram, AskRequest};

/// Where the menu opened, and the tables it's for.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextMenu {
    pub x: f64,
    pub y: f64,
    pub tables: Vec<String>,
}

/// "1 table selected" or "N tables selected".
pub fn selection_heading(count: usize) -> String {
    if count == 1 {
        "1 table selected".to_string()
    } else {
        format!("{count} tables selected")
    }
}

/// The right-click menu for the selected tables (#212, #214, #217, #218).
#[component]
pub fn SelectionMenu(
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
    let toast = use_toast();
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
    let heading = selection_heading(count);
    let names = menu
        .tables
        .iter()
        .map(|key| display_table_name(key))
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
        session.save_layout_or_warn(toast);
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
                for preset in AskPreset::ALL {
                    {
                        let tables = tables.clone();
                        rsx! {
                            button {
                                r#type: "button",
                                class: MENU_ITEM,
                                onclick: move |_| {
                                    on_ask.call(AskRequest { prompt: preset.prompt().to_string(), tables: tables.clone() });
                                    on_close.call(());
                                },
                                PresetIcon { preset }
                                "{preset.label()}"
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
                        ToolIcon { class: MENU_ICON, path: PLUS_ICON }
                        "New group…"
                    }
                }
                if grouped {
                    button {
                        r#type: "button",
                        class: MENU_ITEM,
                        onclick: move |_| {
                            layout.with_mut(|layout| layout.remove_from_groups(&remove_tables));
                            session.save_layout_or_warn(toast);
                            on_close.call(());
                        },
                        ToolIcon { class: MENU_ICON, path: MINUS_ICON }
                        "Remove from group"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heading_counts_the_tables() {
        assert_eq!(selection_heading(1), "1 table selected");
        assert_eq!(selection_heading(3), "3 tables selected");
    }
}
