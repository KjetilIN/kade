//! SQL the user may want: open it in the composer, or run it.

use dioxus::prelude::*;

use super::super::code_block::CodeBlock;
use crate::components::{Button, ButtonVariant};
use crate::contexts::a2ui::ModuleHost;

#[component]
pub fn SqlCard(sql: String, title: Option<String>) -> Element {
    let host = use_context::<ModuleHost>();
    let (open, run) = (sql.clone(), sql.clone());
    rsx! {
        div { class: "a2ui-sql flex flex-col gap-2",
            if let Some(title) = title {
                p { class: "text-[11px] text-fg-muted", "{title}" }
            }
            CodeBlock { code: sql, sql: true }
            div { class: "flex gap-2",
                Button {
                    variant: ButtonVariant::Secondary,
                    button_type: "button",
                    disabled: false,
                    small: true,
                    onclick: move |_| host.open_sql.call(open.clone()),
                    "Open in editor"
                }
                Button {
                    variant: ButtonVariant::Primary,
                    button_type: "button",
                    disabled: false,
                    small: true,
                    onclick: move |_| host.run_sql.call(run.clone()),
                    "Run"
                }
            }
        }
    }
}
