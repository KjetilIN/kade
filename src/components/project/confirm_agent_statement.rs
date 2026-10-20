use dioxus::prelude::*;

use super::code_block::CodeBlock;
use crate::components::dialog::Dialog;
use crate::sql::classify::{affected_tables, classify_sql, StatementKind};
use crate::state::{HotkeyBindings, HotkeyCommand, HotkeyScope};

/// The check before the agent runs a statement that may write (#128): shows
/// the exact SQL and the tables it targets. The approve/reject shortcuts
/// (⌘Y / ⌘N by default) answer it; Escape, the backdrop and × also reject.
/// The dialog takes focus when it opens, so its shortcuts win over the
/// global ones bound to the same keys.
#[component]
pub fn ConfirmAgentStatementDialog(
    sql: String,
    hotkeys: HotkeyBindings,
    on_approve: EventHandler<()>,
    on_reject: EventHandler<()>,
) -> Element {
    let tables = tables_label(&affected_tables(&sql));
    let kind = kind_label(classify_sql(&sql));
    let shortcut = |command| {
        HotkeyBindings::display_binding(hotkeys.binding(command), cfg!(target_os = "macos"))
    };
    let approve_shortcut = shortcut(HotkeyCommand::ApproveAgentStatement);
    let reject_shortcut = shortcut(HotkeyCommand::RejectAgentStatement);

    rsx! {
        div {
            id: "confirm-agent-statement",
            class: "fixed inset-0 z-50 flex items-center justify-center bg-backdrop/72 outline-none",
            tabindex: "-1",
            onmounted: move |mounted| async move {
                let _ = mounted.set_focus(true).await;
            },
            onclick: move |_| on_reject.call(()),
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    event.stop_propagation();
                    event.prevent_default();
                    on_reject.call(());
                    return;
                }
                let Some(key) = HotkeyBindings::event_key(event.key()) else {
                    return;
                };
                let modifiers = event.modifiers();
                let command = hotkeys.command_for_key(
                    HotkeyScope::AgentApproval,
                    &key,
                    modifiers.meta() || modifiers.ctrl(),
                    modifiers.shift(),
                    modifiers.alt(),
                );
                let approved = match command {
                    Some(HotkeyCommand::ApproveAgentStatement) => true,
                    Some(HotkeyCommand::RejectAgentStatement) => false,
                    _ => return,
                };
                // Keep the global dispatcher from also acting on the key
                // (⌘N is New project there).
                event.stop_propagation();
                event.prevent_default();
                if approved {
                    on_approve.call(());
                } else {
                    on_reject.call(());
                }
            },

            Dialog {
                title: "Run this statement?".to_string(),
                on_close: move |()| on_reject.call(()),

                div { class: "flex w-[min(36rem,80vw)] flex-col gap-4",
                    p { class: "text-sm text-fg-muted",
                        "The agent wants to run this statement against the connected database. It runs only if you approve it."
                    }
                    div { class: "flex flex-wrap items-center gap-2 text-sm",
                        span { class: "text-fg-muted", "Affects:" }
                        span { id: "agent-statement-tables", class: "font-medium text-fg", "{tables}" }
                        span { class: "rounded-full border border-error-border px-1.5 py-px text-[11px] text-error",
                            "{kind}"
                        }
                    }
                    div { id: "agent-statement-sql", class: "max-h-64 overflow-y-auto",
                        CodeBlock { code: sql, sql: true }
                    }
                    div { class: "flex justify-end gap-2",
                        button {
                            id: "reject-agent-statement",
                            r#type: "button",
                            class: "flex items-center gap-2 rounded-[6px] border border-border px-3 py-1.5 text-sm text-fg transition hover:bg-bg",
                            onclick: move |_| on_reject.call(()),
                            "Reject"
                            kbd { class: "font-mono text-[11px] text-fg-faint", "{reject_shortcut}" }
                        }
                        button {
                            id: "approve-agent-statement",
                            r#type: "button",
                            class: "flex items-center gap-2 rounded-[6px] border border-error-border bg-error/10 px-3 py-1.5 text-sm text-error transition hover:bg-error/20",
                            onclick: move |_| on_approve.call(()),
                            "Run statement"
                            kbd { class: "font-mono text-[11px] opacity-70", "{approve_shortcut}" }
                        }
                    }
                }
            }
        }
    }
}

/// The targeted tables, or a plain "unknown" when they couldn't be read —
/// never an empty line that could pass for "nothing".
fn tables_label(tables: &[String]) -> String {
    if tables.is_empty() {
        "unknown table".to_string()
    } else {
        tables.join(", ")
    }
}

const fn kind_label(kind: StatementKind) -> &'static str {
    match kind {
        StatementKind::ReadOnly => "Read",
        StatementKind::Mutating => "Changes rows",
        StatementKind::Destructive => "Destructive",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_listed_in_order() {
        assert_eq!(
            tables_label(&["a".to_string(), "app.b".to_string()]),
            "a, app.b"
        );
    }

    #[test]
    fn unreadable_targets_say_unknown() {
        assert_eq!(tables_label(&[]), "unknown table");
        assert_eq!(
            tables_label(&affected_tables("DROP INDEX users_idx")),
            "unknown table"
        );
    }

    #[test]
    fn the_badge_follows_the_classifier() {
        assert_eq!(
            kind_label(classify_sql("DELETE FROM users")),
            "Changes rows"
        );
        assert_eq!(kind_label(classify_sql("DROP TABLE users")), "Destructive");
    }
}
