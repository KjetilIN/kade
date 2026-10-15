use dioxus::prelude::*;

use crate::components::LABEL_CLASS;
use crate::state::{HotkeyBindings, HotkeyCommand, SettingsState};

fn recorded_key(key: Key) -> Option<String> {
    match key {
        Key::Enter => Some("Enter".to_string()),
        Key::Character(value)
            if value.len() == 1
                && value.chars().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, ',' | '.')
                }) =>
        {
            Some(value.to_ascii_uppercase())
        }
        _ => None,
    }
}

#[component]
pub(super) fn KeymapPage(mut draft: Signal<SettingsState>) -> Element {
    let mut recording = use_signal(|| None::<HotkeyCommand>);
    let mut capture_error = use_signal(|| None::<String>);
    // A click doesn't necessarily focus the clicked element in this webview
    // (observed via the e2e harness, but nothing suggests it's harness-only)
    // — without focus somewhere inside this `div`, the keydown below never
    // bubbles up to it at all. Captured once on mount so each "Rebind"
    // button can force focus back here itself rather than relying on the
    // click that opened recording to have done it.
    let mut container_handle = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let hotkeys = draft.read().hotkeys.clone();
    let conflicts = hotkeys.conflicts();
    let rows = HotkeyCommand::ALL.map(|command| {
        let binding = hotkeys.binding(command).to_string();
        let display = HotkeyBindings::display_binding(&binding, cfg!(target_os = "macos"));
        (command, display)
    });

    rsx! {
        div {
            class: "flex max-w-[600px] flex-col gap-4",
            aria_label: "Key bindings",
            tabindex: "-1",
            onmounted: move |event| container_handle.set(Some(event.data())),
            onclick: move |_| {
                // Clicking anything else in this page while recording
                // (a different row, empty space) cancels it — the "Rebind"
                // buttons stop this same click from reaching here via
                // `stop_propagation` so starting a recording isn't
                // immediately cancelled by its own click.
                if recording().is_some() {
                    recording.set(None);
                    capture_error.set(None);
                }
            },
            onkeydown: move |event| {
                let Some(command) = recording() else {
                    return;
                };
                event.stop_propagation();
                event.prevent_default();

                if event.key() == Key::Escape {
                    recording.set(None);
                    capture_error.set(None);
                    return;
                }

                let modifiers = event.modifiers();
                if !(modifiers.meta() || modifiers.ctrl()) {
                    capture_error.set(Some("Hold Command or Control while pressing the shortcut.".to_string()));
                    return;
                }
                let Some(key) = recorded_key(event.key()) else {
                    capture_error.set(Some("Use a letter, number, comma, period, or Enter. Escape cancels.".to_string()));
                    return;
                };
                let binding = HotkeyBindings::binding_for_key(&key, modifiers.shift(), modifiers.alt());
                draft.with_mut(|settings| settings.hotkeys.set_binding(command, binding));
                recording.set(None);
                capture_error.set(None);
            },
            span { class: LABEL_CLASS, "Keyboard shortcuts" }
            for (command, display) in rows {
                div {
                    key: "{command.label()}",
                    class: "flex items-center justify-between gap-4 rounded-[6px] border border-border px-3 py-2",
                    span { class: "text-[13px] text-fg", "{command.label()}" }
                    button {
                        r#type: "button",
                        aria_label: "Rebind {command.label()} shortcut",
                        aria_pressed: recording() == Some(command),
                        class: if recording() == Some(command) {
                            "min-w-[104px] rounded-[6px] border border-accent-border bg-accent/12 px-3 py-1.5 font-mono text-xs text-fg"
                        } else {
                            "min-w-[104px] rounded-[6px] border border-border px-3 py-1.5 font-mono text-xs text-fg-muted transition hover:bg-fg/5"
                        },
                        onclick: move |event| {
                            event.stop_propagation();
                            recording.set(Some(command));
                            capture_error.set(None);
                            if let Some(handle) = container_handle() {
                                spawn(async move {
                                    let _ = handle.set_focus(true).await;
                                });
                            }
                        },
                        if recording() == Some(command) {
                            span { class: "text-accent", "Press a shortcut…" }
                        } else {
                            "{display}"
                        }
                    }
                }
            }
            if let Some(error) = capture_error() {
                p { role: "alert", class: "text-xs text-error", "{error}" }
            }
            if !conflicts.is_empty() {
                div {
                    role: "alert",
                    aria_label: "Conflicting shortcuts",
                    class: "flex flex-col gap-1 rounded-[6px] border border-error-border bg-error/10 p-3 text-xs text-error",
                    for conflict in conflicts {
                        p {
                            "{conflict.first.label()} and {conflict.second.label()} both use {HotkeyBindings::display_binding(&conflict.binding, cfg!(target_os = \"macos\"))}."
                        }
                    }
                    p { "Resolve each duplicate before saving." }
                }
            }
            button {
                r#type: "button",
                aria_label: "Reset shortcuts to defaults",
                class: "self-start rounded-[6px] border border-border px-3 py-2 text-xs text-fg-muted transition hover:bg-fg/5",
                onclick: move |_| {
                    draft.with_mut(|settings| settings.hotkeys = HotkeyBindings::default());
                    recording.set(None);
                    capture_error.set(None);
                },
                "Reset to defaults"
            }
        }
    }
}
