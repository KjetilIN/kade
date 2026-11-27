//! The two calls that wait for the user before they run, shown in place of
//! their tool row: a statement that may write, and a note to save.

use dioxus::prelude::*;

use super::a2ui::{preview_view, TableModule};
use super::tool_row::{status_icon, tool_row_id};
use crate::agent::message::ToolCallId;
use crate::agent::transcript::ToolStatus;
use crate::components::project::transcript::code_block::CodeBlock;
use crate::components::{Button, ButtonVariant};
use crate::contexts::a2ui::ModuleHost;
use crate::sql::classify::{affected_tables, classify_sql, StatementKind};
use crate::state::{HotkeyBindings, HotkeyCommand};

/// A note the agent wants to save, waiting for the user (#218).
#[component]
pub fn NoteApproval(
    call_id: ToolCallId,
    target: String,
    text: String,
    on_approve: EventHandler<(ToolCallId, bool)>,
) -> Element {
    let approve_id = call_id.clone();
    let deny_id = call_id.clone();
    rsx! {
        div {
            id: tool_row_id(&call_id),
            class: "note-approval flex flex-col gap-2 rounded-[6px] border border-accent-border bg-surface p-3 text-xs",
            p { class: "text-fg-muted",
                "The agent wants to save a note on "
                span { class: "font-mono text-accent", "{target}" }
            }
            p { class: "whitespace-pre-wrap text-fg", "{text}" }
            p { class: "text-[11px] text-fg-faint",
                "Saved notes show on the diagram and are shared with the agent in later conversations."
            }
            div { class: "flex gap-2",
                Button {
                    variant: ButtonVariant::Primary,
                    button_type: "button",
                    disabled: false,
                    small: true,
                    onclick: move |_| on_approve.call((approve_id.clone(), true)),
                    "Save note"
                }
                Button {
                    variant: ButtonVariant::Secondary,
                    button_type: "button",
                    disabled: false,
                    small: true,
                    onclick: move |_| on_approve.call((deny_id.clone(), false)),
                    "Discard"
                }
            }
        }
    }
}

/// The check before the agent runs a statement that may write (#128),
/// shown in place of its tool row: the exact SQL and the tables it targets.
/// The approve/reject shortcuts (⌘Y / ⌘N by default) are handled by the
/// project page, so they work wherever focus is.
#[component]
pub fn StatementApproval(
    call_id: ToolCallId,
    sql: String,
    /// A read-only query for the rows the statement would change.
    #[props(default)]
    preview: Option<String>,
    hotkeys: HotkeyBindings,
    on_approve: EventHandler<(ToolCallId, bool)>,
) -> Element {
    let tables = tables_label(&affected_tables(&sql));
    let kind = kind_label(classify_sql(&sql));
    let shortcut = |command| {
        HotkeyBindings::display_binding(hotkeys.binding(command), cfg!(target_os = "macos"))
    };
    let approve_shortcut = shortcut(HotkeyCommand::ApproveAgentStatement);
    let reject_shortcut = shortcut(HotkeyCommand::RejectAgentStatement);
    let approve_id = call_id.clone();
    let reject_id = call_id.clone();
    // Outside a project page there's nothing to run the preview with.
    let host = try_use_context::<ModuleHost>();
    let preview = preview
        .is_some()
        .then_some(host)
        .flatten()
        .map(|host| preview_view(&host, &call_id));

    rsx! {
        div {
            id: tool_row_id(&call_id),
            role: "group",
            aria_label: "Run this statement?",
            class: "flex flex-col gap-3 rounded-[6px] border border-error-border bg-error/5 p-3",
            div { class: "flex items-center gap-2 font-mono text-xs text-fg-muted",
                {status_icon(&ToolStatus::AwaitingApproval)}
                span { class: "font-sans text-[13px] font-medium text-fg", "Run this statement?" }
            }
            p { class: "text-[12px] text-fg-muted",
                "The agent wants to run this statement against the connected database. It runs only if you approve it."
            }
            div { class: "flex flex-wrap items-center gap-2 text-xs",
                span { class: "text-fg-muted", "Affects:" }
                span {
                    id: "agent-statement-tables",
                    class: "font-medium text-fg",
                    "{tables}"
                }
                span { class: "rounded-full border border-error-border px-1.5 py-px text-[11px] text-error",
                    "{kind}"
                }
            }
            div {
                id: "agent-statement-sql",
                class: "max-h-64 overflow-y-auto text-xs",
                CodeBlock { code: sql, sql: true }
            }
            if let Some(view) = preview {
                div { id: "agent-statement-preview", class: "flex flex-col gap-1.5",
                    span { class: "text-xs text-fg-muted", "Rows it would change:" }
                    TableModule { view }
                }
            }
            div { class: "flex justify-end gap-2",
                button {
                    id: "reject-agent-statement",
                    r#type: "button",
                    class: "flex items-center gap-2 rounded-[6px] border border-border px-3 py-1.5 text-sm text-fg transition hover:bg-bg",
                    onclick: move |_| on_approve.call((reject_id.clone(), false)),
                    "Reject"
                    kbd { class: "font-mono text-[11px] text-fg-faint", "{reject_shortcut}" }
                }
                button {
                    id: "approve-agent-statement",
                    r#type: "button",
                    class: "flex items-center gap-2 rounded-[6px] border border-error-border bg-error/10 px-3 py-1.5 text-sm text-error transition hover:bg-error/20",
                    onclick: move |_| on_approve.call((approve_id.clone(), true)),
                    "Run statement"
                    kbd { class: "font-mono text-[11px] opacity-70", "{approve_shortcut}" }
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
