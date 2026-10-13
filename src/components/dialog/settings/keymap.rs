use dioxus::prelude::*;

use crate::components::modifier_label;

struct Shortcut {
    action: &'static str,
    context: &'static str,
    /// Key shown after the per-OS modifier label (e.g. "N" -> "⌘N"/"CtrlN").
    key: &'static str,
}

/// Every currently-implemented shortcut. Read-only reference for now
/// (rebinding is a separate follow-up issue, #109) — there's no central
/// shortcut registry yet, so this list is kept in sync with the actual
/// `use_global_shortcut`/`onkeydown` call sites by hand.
const SHORTCUTS: &[Shortcut] = &[
    Shortcut {
        action: "New project",
        context: "Anywhere",
        key: "N",
    },
    Shortcut {
        action: "Open project",
        context: "Anywhere",
        key: "O",
    },
    Shortcut {
        action: "Settings",
        context: "Anywhere",
        key: ",",
    },
    Shortcut {
        action: "Run query",
        context: "Query input focused",
        key: "Enter",
    },
    Shortcut {
        action: "Expand/minimize input",
        context: "Query input focused",
        key: "E",
    },
    Shortcut {
        action: "Refresh schema",
        context: "Project open",
        key: "R",
    },
];

#[component]
pub(super) fn KeymapPage() -> Element {
    let modifier = modifier_label(cfg!(target_os = "macos"));

    rsx! {
        div { class: "flex max-w-[600px] flex-col gap-3",
            table { class: "w-full border-collapse text-left text-[13px]",
                thead {
                    tr {
                        th { class: "border-b border-border pb-2 pr-4 font-medium text-fg-muted", "Action" }
                        th { class: "border-b border-border pb-2 pr-4 font-medium text-fg-muted", "Context" }
                        th { class: "border-b border-border pb-2 font-medium text-fg-muted", "Shortcut" }
                    }
                }
                tbody {
                    for shortcut in SHORTCUTS {
                        tr { key: "{shortcut.action}",
                            td { class: "border-b border-border/50 py-2 pr-4 text-fg", "{shortcut.action}" }
                            td { class: "border-b border-border/50 py-2 pr-4 text-fg-faint", "{shortcut.context}" }
                            td { class: "border-b border-border/50 py-2",
                                span {
                                    class: "rounded-[4px] border border-border bg-bg px-1.5 py-0.5 font-mono text-[11px] text-fg-faint",
                                    "{modifier}{shortcut.key}"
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
mod tests {
    use super::*;

    #[test]
    fn every_shortcut_has_a_non_empty_action_context_and_key() {
        assert!(!SHORTCUTS.is_empty());
        for shortcut in SHORTCUTS {
            assert!(!shortcut.action.is_empty());
            assert!(!shortcut.context.is_empty());
            assert!(!shortcut.key.is_empty());
        }
    }

    #[test]
    fn shortcut_actions_are_unique() {
        let mut actions: Vec<&str> = SHORTCUTS.iter().map(|s| s.action).collect();
        let unique_count = {
            actions.sort_unstable();
            actions.dedup();
            actions.len()
        };
        assert_eq!(unique_count, SHORTCUTS.len());
    }
}
