//! The Agent tab: the conversation, with each turn's tool calls grouped
//! into one run above the answer. A running turn's run is open so its
//! calls can be watched; once the turn ends it stays listed, or collapses
//! to "N steps" when the `collapse_tool_calls` setting is on.

use std::collections::HashSet;

use dioxus::prelude::*;

use crate::agent::message::{NoticeAction, ToolCallId};
use crate::agent::tools::output::UiAction;
use crate::agent::tools::tool_types::ToolType;
use crate::agent::transcript::{blocks, pending_step, sql_of, Block, ChatItem, Run, ToolStatus};
use crate::components::project::code_block::CodeBlock;
use crate::components::project::markdown::MarkdownText;
use crate::components::project::notice_banner::NoticeBanner;
use crate::components::project::MiniDiagram;
use crate::components::{Button, ButtonVariant, IconCheck, IconChevron, IconX, Spinner};
use crate::db::schema::SchemaSnapshot;
use crate::sql::classify::{affected_tables, classify_sql, StatementKind};
use crate::state::{HotkeyBindings, HotkeyCommand};

/// Within this many pixels of the bottom, the transcript keeps following
/// new content.
const FOLLOW_THRESHOLD_PX: u32 = 40;

/// The one-line heading of a tool call's row.
fn tool_summary(name: &str, status: &ToolStatus) -> String {
    match status {
        ToolStatus::Running => format!("Running {name}…"),
        ToolStatus::AwaitingApproval => format!("{name} needs your approval"),
        ToolStatus::Done(output) if output.is_error => format!("{name} failed"),
        ToolStatus::Done(_) => format!("Tool {name}"),
    }
}

/// The table a call is about, shown as a chip next to its heading. The
/// default `public` schema is left out.
fn table_label(args: &serde_json::Value) -> Option<String> {
    let table = args.get("table")?.as_str()?;
    let unqualified = table
        .get(..7)
        .filter(|prefix| prefix.eq_ignore_ascii_case("public."))
        .map_or(table, |_| &table[7..]);
    Some(unqualified.to_string())
}

/// Keeps the scroll container pinned to the bottom as the transcript grows,
/// until the user scrolls up; scrolling back down resumes following. Only
/// an upward scroll stops it, since the scroll event of our own jump to the
/// bottom can arrive after more content was added. The container is shared
/// with the Query tab and outlives the transcript, so its scroll listener is
/// only added once.
fn follow_bottom_script() -> String {
    format!(
        "const transcript = document.getElementById('agent-transcript');
        const el = transcript?.closest('.output-scroll');
        if (el) {{
            el.dataset.follow = 'true';
            if (!el.dataset.followListener) {{
                el.dataset.followListener = 'true';
                let lastTop = el.scrollTop;
                el.addEventListener('scroll', () => {{
                    const gap = el.scrollHeight - el.scrollTop - el.clientHeight;
                    if (gap < {FOLLOW_THRESHOLD_PX}) el.dataset.follow = 'true';
                    else if (el.scrollTop < lastTop) el.dataset.follow = 'false';
                    lastTop = el.scrollTop;
                }});
            }}
            new ResizeObserver(() => {{
                if (el.dataset.follow !== 'false') el.scrollTop = el.scrollHeight;
            }}).observe(transcript);
        }}"
    )
}

/// Jumps to the bottom of the transcript and follows it again, e.g. after
/// the user sends a message.
pub fn follow_agent_transcript() {
    let _ = document::eval(
        "const el = document.getElementById('agent-transcript')?.closest('.output-scroll');
        if (el) { el.dataset.follow = 'true'; el.scrollTop = el.scrollHeight; }",
    );
}

/// The collapsed run's line, e.g. "3 steps · 1 recovered".
fn run_summary(run: &Run) -> String {
    let steps = if run.steps == 1 {
        "1 step".to_string()
    } else {
        format!("{} steps", run.steps)
    };
    if run.recovered == 0 {
        steps
    } else {
        format!("{steps} · {} recovered", run.recovered)
    }
}

/// The element id of a call's row, for scrolling to it.
pub fn tool_row_id(call_id: &ToolCallId) -> String {
    format!("tool-{}", call_id.0)
}

/// The argument as shown: pretty JSON (SQL is shown highlighted instead).
fn json_detail(args: &serde_json::Value) -> String {
    serde_json::to_string_pretty(args).unwrap_or_else(|_| args.to_string())
}

#[component]
pub fn AgentTranscript(
    items: Vec<ChatItem>,
    running: bool,
    /// The keys of runs the user opened after their turn ended.
    open_runs: Signal<HashSet<String>>,
    /// Fold a finished turn's tool calls into one "N steps" line.
    collapse_tool_calls: bool,
    /// For the approve/reject shortcut labels.
    hotkeys: HotkeyBindings,
    on_approve: EventHandler<(ToolCallId, bool)>,
    on_notice_action: EventHandler<NoticeAction>,
    /// "Open in diagram" on a diagram drawn in the chat: its tables and
    /// caption.
    on_open_tables: EventHandler<(Vec<String>, String)>,
) -> Element {
    let blocks = blocks(&items);
    let thinking = pending_step(&items, running);
    rsx! {
        div {
            id: "agent-transcript",
            // `flex-none`: as a shrinkable flex item it would stay the
            // container's height and overflow it, and the ResizeObserver
            // that follows the bottom would never see it grow.
            class: "flex min-h-full flex-none flex-col gap-4",
            onmounted: move |_| {
                let _ = document::eval(&follow_bottom_script());
            },
            if blocks.is_empty() {
                p { class: "m-auto text-sm text-fg-faint",
                    "Ask a question about your database in Agent mode."
                }
            }
            for (index , block) in blocks.into_iter().enumerate() {
                match block {
                    Block::User(text) => rsx! {
                        div { key: "{index}", class: "flex justify-end",
                            p { class: "max-w-[80%] whitespace-pre-wrap rounded-lg bg-user-bubble px-3 py-2.5 text-[13.5px] text-fg",
                                "{text}"
                            }
                        }
                    },
                    Block::Context(context) => {
                        let count = context.tables.len();
                        let names = context
                            .tables
                            .iter()
                            .map(|table| table.strip_prefix("public.").unwrap_or(table))
                            .collect::<Vec<_>>()
                            .join(", ");
                        rsx! {
                            details {
                                key: "{index}",
                                class: "agent-context -mt-2 self-end text-right text-[11px] text-fg-muted",
                                summary { class: "cursor-pointer list-none",
                                    span { class: "rounded-full border border-accent-border px-2 py-0.5 text-accent",
                                        if count == 1 { "1 table from the diagram" } else { "{count} tables from the diagram" }
                                    }
                                    span { class: "ml-2 text-fg-faint", "{names}" }
                                }
                                pre { class: "mt-2 max-w-[80%] whitespace-pre-wrap rounded border border-border bg-bg p-2 text-left font-mono text-fg-muted",
                                    "{context.text}"
                                }
                            }
                        }
                    }
                    Block::Assistant(text) => rsx! {
                        MarkdownText { key: "{index}", text }
                    },
                    Block::Notice(notice) => rsx! {
                        NoticeBanner { key: "{index}", notice, on_action: on_notice_action }
                    },
                    Block::Run(run) => {
                        let live = run.latest && running;
                        let pending = run.items.iter().any(|item| {
                            matches!(item, ChatItem::Tool { status: ToolStatus::AwaitingApproval, .. })
                        });
                        // A live or paused run can't be collapsed.
                        let collapsible = collapse_tool_calls && !live && !pending;
                        let open = !collapsible || open_runs.read().contains(&run.key);
                        let diagrams = diagrams_in(&run.items);
                        rsx! {
                            RunGroup {
                                key: "{run.key}",
                                run,
                                open,
                                collapsible,
                                open_runs,
                                hotkeys: hotkeys.clone(),
                                on_approve,
                            }
                            // Shown under the run even when it's collapsed:
                            // the diagram is part of the answer.
                            for (call_id, tables, caption) in diagrams {
                                {
                                    let keys: Vec<String> = crate::state::diagram::tables(&tables)
                                        .map(|(key, _, _)| key)
                                        .collect();
                                    let open_caption = caption.clone();
                                    rsx! {
                                        MiniDiagram {
                                            key: "diagram-{call_id.0}",
                                            tables,
                                            caption,
                                            on_open: move |()| on_open_tables.call((keys.clone(), open_caption.clone())),
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(label) = thinking {
                div {
                    id: "agent-thinking",
                    role: "status",
                    class: "flex items-center gap-2 px-2 py-1.5 font-mono text-xs text-fg-muted",
                    Spinner { class: "h-3.5 w-3.5" }
                    "{label}"
                }
            }
        }
    }
}

#[component]
fn RunGroup(
    run: Run,
    open: bool,
    collapsible: bool,
    open_runs: Signal<HashSet<String>>,
    hotkeys: HotkeyBindings,
    on_approve: EventHandler<(ToolCallId, bool)>,
) -> Element {
    let summary = run_summary(&run);
    let key = run.key.clone();
    rsx! {
        div { class: "flex flex-col gap-1",
            if collapsible {
                button {
                    r#type: "button",
                    class: "flex w-fit items-center gap-2 rounded-[6px] px-1 py-0.5 font-mono text-xs text-fg-muted transition hover:text-fg",
                    aria_expanded: "{open}",
                    onclick: move |_| {
                        open_runs.with_mut(|runs| {
                            if !runs.remove(&key) {
                                runs.insert(key.clone());
                            }
                        });
                    },
                    IconChevron { class: "h-3 w-3 transition", open }
                    IconCheck { class: "h-3.5 w-3.5 text-accent" }
                    "{summary}"
                }
            }
            if open {
                div { class: if collapsible { "ml-2 flex flex-col gap-1 border-l border-border pl-3" } else { "flex flex-col gap-1" },
                    for (index , item) in run.items.into_iter().enumerate() {
                        match item {
                            ChatItem::Tool { call_id, name, args, status } => {
                                let statement = (status == ToolStatus::AwaitingApproval
                                    && name == ToolType::ExecuteStatement.name())
                                    .then(|| sql_of(&args).map(str::to_string))
                                    .flatten();
                                let note = (status == ToolStatus::AwaitingApproval
                                    && name == ToolType::ProposeNote.name())
                                    .then(|| note_of(&args))
                                    .flatten();
                                if let Some((target, text)) = note {
                                    rsx! {
                                        NoteApproval { key: "{call_id.0}", call_id, target, text, on_approve }
                                    }
                                } else {
                                match statement {
                                    Some(sql) => rsx! {
                                        StatementApproval {
                                            key: "{call_id.0}",
                                            call_id,
                                            sql,
                                            hotkeys: hotkeys.clone(),
                                            on_approve,
                                        }
                                    },
                                    None => rsx! {
                                        ToolRow { key: "{call_id.0}", call_id, name, args, status, on_approve }
                                    },
                                }
                                }
                            }
                            ChatItem::Assistant(text) => rsx! {
                                div { key: "{index}", class: "text-fg-muted",
                                    MarkdownText { text }
                                }
                            },
                            _ => rsx! {},
                        }
                    }
                }
            }
        }
    }
}

/// The diagrams `show_in_diagram` drew in a run (#214), in order.
fn diagrams_in(items: &[ChatItem]) -> Vec<(ToolCallId, SchemaSnapshot, String)> {
    items
        .iter()
        .filter_map(|item| match item {
            ChatItem::Tool {
                call_id,
                status: ToolStatus::Done(output),
                ..
            } => match &output.ui {
                Some(UiAction::ShowTables { tables, caption }) => {
                    Some((call_id.clone(), tables.clone(), caption.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Where a `propose_note` call would pin its note, and the note.
fn note_of(args: &serde_json::Value) -> Option<(String, String)> {
    let table = args.get("table")?.as_str()?;
    let text = args.get("text")?.as_str()?;
    let target = match args.get("column").and_then(serde_json::Value::as_str) {
        Some(column) if !column.trim().is_empty() => format!("{table}.{column}"),
        _ => table.to_string(),
    };
    Some((target, text.to_string()))
}

/// A note the agent wants to save, waiting for the user (#218).
#[component]
fn NoteApproval(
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
            p { class: "text-[11px] text-fg-faint", "Saved notes show on the diagram and are shared with the agent in later conversations." }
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

#[component]
fn ToolRow(
    call_id: ToolCallId,
    name: String,
    args: serde_json::Value,
    status: ToolStatus,
    on_approve: EventHandler<(ToolCallId, bool)>,
) -> Element {
    let mut expanded = use_signal(|| false);
    let failed = matches!(&status, ToolStatus::Done(output) if output.is_error);
    let can_expand = status != ToolStatus::Running;
    let open = expanded() && can_expand;
    let frame = match (open, failed) {
        (false, _) => "border-transparent",
        (true, true) => "border-error-border",
        (true, false) => "border-accent-border",
    };
    let text_class = if failed {
        "text-error-text"
    } else {
        "text-fg-muted"
    };
    let summary = tool_summary(&name, &status);
    let table = table_label(&args);
    let approve_id = call_id.clone();
    let deny_id = call_id.clone();

    rsx! {
        div {
            id: tool_row_id(&call_id),
            class: "rounded-[6px] border {frame} px-2 py-1.5 text-xs",
            div { class: "flex items-center gap-2",
                button {
                    r#type: "button",
                    class: "flex min-w-0 flex-1 items-center gap-2 text-left font-mono {text_class} disabled:cursor-default",
                    disabled: !can_expand,
                    aria_expanded: "{open}",
                    onclick: move |_| expanded.set(!expanded()),
                    {status_icon(&status)}
                    span { class: "truncate", "{summary}" }
                    if let Some(table) = table {
                        span { class: "flex-none rounded-full border border-accent-border px-1.5 py-px text-[11px] text-accent",
                            "{table}"
                        }
                    }
                    if can_expand {
                        IconChevron { class: "h-3 w-3 flex-none text-fg-faint transition", open }
                    }
                }
                if status == ToolStatus::AwaitingApproval {
                    Button {
                        variant: ButtonVariant::Primary,
                        button_type: "button",
                        disabled: false,
                        small: true,
                        onclick: move |_| on_approve.call((approve_id.clone(), true)),
                        "Approve"
                    }
                    Button {
                        variant: ButtonVariant::Secondary,
                        button_type: "button",
                        disabled: false,
                        small: true,
                        onclick: move |_| on_approve.call((deny_id.clone(), false)),
                        "Deny"
                    }
                }
            }
            if open {
                div { class: "mt-2 flex flex-col gap-1.5",
                    p { class: "text-[10px] tracking-wide text-fg-faint", "ARGUMENT" }
                    if let Some(sql) = sql_of(&args) {
                        CodeBlock { code: sql.to_string(), sql: true }
                    } else {
                        pre { class: "whitespace-pre-wrap rounded border border-border bg-bg p-2 font-mono text-fg-muted",
                            "{json_detail(&args)}"
                        }
                    }
                    if let ToolStatus::Done(output) = &status {
                        p { class: "mt-1 text-[10px] tracking-wide text-fg-faint", "OUTPUT" }
                        pre {
                            class: if output.is_error { "max-h-64 overflow-auto whitespace-pre-wrap rounded border border-border bg-bg p-2 font-mono text-error-text" } else { "max-h-64 overflow-auto whitespace-pre rounded border border-border bg-bg p-2 font-mono text-fg" },
                            "{output.content}"
                        }
                    }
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
fn StatementApproval(
    call_id: ToolCallId,
    sql: String,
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
                span { id: "agent-statement-tables", class: "font-medium text-fg", "{tables}" }
                span { class: "rounded-full border border-error-border px-1.5 py-px text-[11px] text-error",
                    "{kind}"
                }
            }
            div { id: "agent-statement-sql", class: "max-h-64 overflow-y-auto text-xs",
                CodeBlock { code: sql, sql: true }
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

fn status_icon(status: &ToolStatus) -> Element {
    match status {
        ToolStatus::Running => rsx! {
            Spinner { class: "h-3.5 w-3.5" }
        },
        ToolStatus::AwaitingApproval => rsx! {
            span { class: "mx-1 h-2 w-2 flex-none rounded-full bg-accent" }
        },
        ToolStatus::Done(output) if output.is_error => rsx! {
            span { class: "flex h-3.5 w-3.5 flex-none items-center justify-center rounded-full bg-error",
                IconX { class: "h-2 w-2 text-white" }
            }
        },
        ToolStatus::Done(_) => rsx! {
            IconCheck { class: "h-3.5 w-3.5 flex-none text-accent" }
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agent::tools::output::ToolOutput;

    #[test]
    fn summaries_describe_each_status() {
        assert_eq!(
            tool_summary("read_schema", &ToolStatus::Running),
            "Running read_schema…"
        );
        assert_eq!(
            tool_summary("select_query", &ToolStatus::AwaitingApproval),
            "select_query needs your approval"
        );
        assert_eq!(
            tool_summary(
                "select_query",
                &ToolStatus::Done(ToolOutput::ok("x", false))
            ),
            "Tool select_query"
        );
        assert_eq!(
            tool_summary("select_query", &ToolStatus::Done(ToolOutput::error("bad"))),
            "select_query failed"
        );
    }

    #[test]
    fn table_labels_leave_out_the_public_schema() {
        assert_eq!(
            table_label(&json!({ "table": "public.users" })).as_deref(),
            Some("users")
        );
        assert_eq!(
            table_label(&json!({ "table": "PUBLIC.users" })).as_deref(),
            Some("users")
        );
        assert_eq!(
            table_label(&json!({ "table": "billing.invoices" })).as_deref(),
            Some("billing.invoices")
        );
        assert_eq!(
            table_label(&json!({ "table": "orders" })).as_deref(),
            Some("orders")
        );
        assert_eq!(table_label(&json!({ "sql": "SELECT 1" })), None);
    }

    fn run(steps: usize, recovered: usize) -> Run {
        Run {
            key: "a".into(),
            items: Vec::new(),
            steps,
            recovered,
            latest: false,
        }
    }

    #[test]
    fn run_summaries_count_steps_and_recoveries() {
        assert_eq!(run_summary(&run(1, 0)), "1 step");
        assert_eq!(run_summary(&run(4, 0)), "4 steps");
        assert_eq!(run_summary(&run(3, 1)), "3 steps · 1 recovered");
    }

    #[test]
    fn json_arguments_are_pretty_printed() {
        assert_eq!(
            json_detail(&json!({ "table": "users" })),
            "{\n  \"table\": \"users\"\n}"
        );
    }

    #[test]
    fn row_ids_are_derived_from_the_call_id() {
        assert_eq!(tool_row_id(&ToolCallId("toolu_1".into())), "tool-toolu_1");
    }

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

    #[test]
    fn diagrams_come_from_finished_show_in_diagram_calls() {
        let shown = ToolOutput::ok("shown", false).with_ui(UiAction::ShowTables {
            tables: SchemaSnapshot::default(),
            caption: "Orders".into(),
        });
        let tool = |id: &str, status: ToolStatus| ChatItem::Tool {
            call_id: ToolCallId(id.into()),
            name: ToolType::ShowInDiagram.name().into(),
            args: json!({}),
            status,
        };
        let items = vec![
            tool("a", ToolStatus::Running),
            tool("b", ToolStatus::Done(shown)),
            tool("c", ToolStatus::Done(ToolOutput::error("nope"))),
            ChatItem::Assistant("text".into()),
        ];
        let found = diagrams_in(&items);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, ToolCallId("b".into()));
        assert_eq!(found[0].2, "Orders");
    }
}
