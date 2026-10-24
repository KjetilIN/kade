//! One tool call in a run: a one-line heading that expands to show the
//! call's arguments and output.

use dioxus::prelude::*;

use crate::agent::message::ToolCallId;
use crate::agent::transcript::{sql_of, ToolStatus};
use crate::components::project::transcript::code_block::CodeBlock;
use crate::components::{Button, ButtonVariant, IconCheck, IconChevron, IconX, Spinner};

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

/// The element id of a call's row, for scrolling to it.
pub fn tool_row_id(call_id: &ToolCallId) -> String {
    format!("tool-{}", call_id.0)
}

/// The argument as shown: pretty JSON (SQL is shown highlighted instead).
fn json_detail(args: &serde_json::Value) -> String {
    serde_json::to_string_pretty(args).unwrap_or_else(|_| args.to_string())
}

#[component]
pub fn ToolRow(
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
                        IconChevron {
                            class: "h-3 w-3 flex-none text-fg-faint transition",
                            open,
                        }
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
                        p { class: "mt-1 text-[10px] tracking-wide text-fg-faint",
                            "OUTPUT"
                        }
                        pre { class: if output.is_error { "max-h-64 overflow-auto whitespace-pre-wrap rounded border border-border bg-bg p-2 font-mono text-error-text" } else { "max-h-64 overflow-auto whitespace-pre rounded border border-border bg-bg p-2 font-mono text-fg" },
                            "{output.content}"
                        }
                    }
                }
            }
        }
    }
}

pub fn status_icon(status: &ToolStatus) -> Element {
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
}
