use dioxus::prelude::*;

use crate::components::syntax::syntax_class;
use crate::components::{Button, ButtonVariant, IconCheck, IconErrorCircle};
use crate::db::query_error::ClassifiedQueryError;
use crate::sql::highlight::{apply_error_marker, highlighted_spans};

/// Renders a classified query failure. Purely presentational — all the
/// classification (category, suggestion, position span, ...) already
/// happened in `db::query_error::classify`; this just lays it out.
#[component]
pub fn QueryErrorDisplay(error: ClassifiedQueryError, on_rerun: EventHandler<String>) -> Element {
    let mut copied = use_signal(|| false);
    let segments = apply_error_marker(
        highlighted_spans(&error.statement_text),
        error.position_span,
    )
    .into_iter()
    .map(|(text, syntax, is_error)| (text, syntax_class(syntax), is_error));
    let has_position = error.position_span.is_some();

    rsx! {
        div {
            class: "flex flex-col gap-3 rounded-[9px] border border-error-border bg-error/10 p-4",

            if error.succeeded_before > 0 {
                div {
                    class: "flex items-center gap-1.5 text-xs text-success",
                    IconCheck { class: "h-3.5 w-3.5" }
                    "Statement {error.succeeded_before} of {error.statement_count} ran successfully"
                }
            }

            div {
                class: "flex items-center gap-2",
                IconErrorCircle { class: "h-5 w-5 flex-none text-error" }
                span {
                    class: "font-mono text-[11px] uppercase tracking-wide text-error",
                    "{error.category.label()}"
                }
            }

            p { class: "text-sm font-medium text-fg", "{error.headline}" }

            // The statement itself, re-highlighted with the offending token
            // wavy-underlined — only when there's a position to point at
            // (syntax errors with a Postgres-reported position); otherwise
            // just the raw database error text below is enough context.
            if has_position {
                div {
                    class: "overflow-x-auto rounded-[6px] border border-border bg-bg px-3 py-2 font-mono text-xs",
                    for (text , class , is_error) in segments {
                        span {
                            class: if is_error { format!("{class} underline decoration-error decoration-wavy") } else { class.to_string() },
                            "{text}"
                        }
                    }
                }
            }

            div {
                class: "overflow-x-auto rounded-[6px] border border-border bg-bg px-3 py-2 font-mono text-xs text-fg-faint",
                "{error.raw_message}"
            }

            if let Some(suggestion) = error.suggestion.clone() {
                button {
                    r#type: "button",
                    class: "flex items-center gap-1.5 self-start rounded-[6px] border border-accent-border bg-accent/10 px-3 py-1.5 text-xs transition hover:bg-accent/20",
                    onclick: move |_| on_rerun.call(suggestion.corrected_submission.clone()),
                    span { class: "font-medium text-accent", "{suggestion.label}" }
                    span { class: "text-fg-faint", "— click to fix and re-run" }
                }
            }

            if let Some(detail) = &error.permission_detail {
                p { class: "text-xs text-fg-faint", "{detail}" }
            }

            div {
                class: "flex items-center gap-3 pt-1",
                Button {
                    variant: ButtonVariant::Secondary,
                    button_type: "button".to_string(),
                    disabled: false,
                    // Stub for now — wiring this up to an actual agent-driven
                    // fix is a separate, bigger follow-up issue.
                    onclick: move |_| {},
                    "Ask kade to fix this"
                }
                button {
                    r#type: "button",
                    class: "text-xs text-fg-faint transition hover:text-fg",
                    onclick: move |_| {
                        if let Ok(encoded) = serde_json::to_string(&error.raw_message) {
                            let _ = document::eval(&format!("navigator.clipboard.writeText({encoded})"));
                        }
                        copied.set(true);
                    },
                    if copied() { "Copied!" } else { "Copy error" }
                }
            }
        }
    }
}
