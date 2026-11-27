//! Data-quality issues from the latest profile, each with a query that
//! lists the rows behind it.

use dioxus::prelude::*;

use crate::agent::a2ui::health_rows;
use crate::components::{Button, ButtonVariant};
use crate::contexts::a2ui::ModuleHost;

#[component]
pub fn HealthView(table: Option<String>, interactive: bool) -> Element {
    let host = use_context::<ModuleHost>();
    let profile = host.profile.read();
    let schema = host.schema.read();
    let (Some(profile), Some(schema)) = (profile.as_ref(), schema.as_ref()) else {
        let enabled = interactive && !(host.agent_running)();
        return rsx! {
            div { class: "a2ui-health flex items-center gap-2 text-xs text-fg-muted",
                "No data-quality profile yet."
                Button {
                    variant: ButtonVariant::Secondary,
                    button_type: "button",
                    disabled: !enabled,
                    small: true,
                    onclick: move |_| host.reply.call("Profile the schema and check data quality.".to_string()),
                    "Run profile"
                }
            }
        };
    };
    let rows = match health_rows(profile, table.as_deref(), schema) {
        Ok(rows) => rows,
        Err(error) => {
            return rsx! {
                p { class: "text-[11px] text-error-text", "{error}" }
            };
        }
    };
    if rows.is_empty() {
        return rsx! {
            p { class: "a2ui-health text-xs text-success", "No data-quality issues found." }
        };
    }
    rsx! {
        ul { class: "a2ui-health flex flex-col divide-y divide-border rounded-[6px] border border-border bg-bg text-xs",
            for (index, row) in rows.into_iter().enumerate() {
                li { key: "{index}", class: "flex items-center gap-2 px-3 py-1.5",
                    span {
                        class: if row.serious { "h-1.5 w-1.5 flex-none rounded-full bg-error-text" } else { "h-1.5 w-1.5 flex-none rounded-full bg-fg-faint" },
                    }
                    span { class: if row.serious { "min-w-0 flex-1 text-error-text" } else { "min-w-0 flex-1 text-fg-muted" },
                        "{row.text}"
                    }
                    if let Some(sql) = row.fix_sql {
                        button {
                            r#type: "button",
                            class: "flex-none rounded-[5px] px-1.5 py-0.5 text-[11px] text-fg-muted transition hover:bg-surface hover:text-fg",
                            title: "{sql}",
                            onclick: move |_| host.open_sql.call(sql.clone()),
                            "Fix query"
                        }
                    }
                }
            }
        }
    }
}
