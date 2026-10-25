//! The side panel listing one table's notes, with a composer.

use std::rc::Rc;

use dioxus::prelude::*;

use super::icons::{ToolIcon, CLOSE_ICON, TABLE_ICON, TRASH_ICON};
use super::model::age_label;
use super::style::MENU_HEADING;
use crate::components::HexagonMark;
use crate::contexts::toast::use_toast;
use crate::db::schema::display_table_name;
use crate::session::diagram::use_diagram;
use crate::state::notes::{Note, NoteAuthor};
use crate::state::now_secs;

/// The right-hand panel for one table (#218): its notes, newest first,
/// with a composer at the bottom. Built from labelled sections so a later
/// feature can add its own under the notes.
#[component]
pub fn NotesPanel(table_key: String, compose: Signal<bool>, on_close: EventHandler<()>) -> Element {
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
                    "{display_table_name(&table_key)}"
                }
                button {
                    r#type: "button",
                    aria_label: "Close notes",
                    class: "flex h-6 w-6 flex-none items-center justify-center rounded-[5px] text-fg-faint transition hover:bg-bg hover:text-fg",
                    onclick: move |_| on_close.call(()),
                    ToolIcon { path: CLOSE_ICON, class: "h-3.5 w-3.5" }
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
