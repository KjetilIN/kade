//! How a turn-ending notice looks: one component, three tiers.

use dioxus::prelude::*;

use crate::agent::message::{AgentNotice, NoticeAction, NoticeTier};
use crate::components::{Button, ButtonVariant, IconWarningTriangle, IconX};

const fn action_label(action: NoticeAction) -> &'static str {
    match action {
        NoticeAction::OpenProviderSettings(_) => "Open Settings",
    }
}

#[component]
pub fn NoticeBanner(notice: AgentNotice, on_action: EventHandler<NoticeAction>) -> Element {
    let (frame, text) = match notice.tier {
        NoticeTier::Alert => ("border-error-border", "text-fg"),
        NoticeTier::Notice => ("border-accent-border", "text-fg"),
        NoticeTier::Soft => ("border-border", "text-fg-muted"),
    };
    rsx! {
        div {
            role: if notice.tier == NoticeTier::Soft { "status" } else { "alert" },
            class: "flex items-center gap-2.5 rounded-lg border {frame} px-3 py-2 text-[13px]",
            {notice_icon(notice.tier)}
            p { class: "flex-1 {text}", "{notice.message}" }
            if let Some(action) = notice.action {
                Button {
                    variant: ButtonVariant::Primary,
                    button_type: "button",
                    disabled: false,
                    small: true,
                    onclick: move |_| on_action.call(action),
                    "{action_label(action)}"
                }
            }
        }
    }
}

/// The tier's icon: a filled red circle with a cross, an amber warning
/// triangle, or a faint outlined circle.
pub fn notice_icon(tier: NoticeTier) -> Element {
    match tier {
        NoticeTier::Alert => rsx! {
            span { class: "flex h-4 w-4 flex-none items-center justify-center rounded-full bg-error",
                IconX { class: "h-2.5 w-2.5 text-white" }
            }
        },
        NoticeTier::Notice => rsx! {
            IconWarningTriangle { class: "h-4 w-4 flex-none text-accent" }
        },
        NoticeTier::Soft => rsx! {
            span { class: "h-3.5 w-3.5 flex-none rounded-full border border-fg-faint" }
        },
    }
}
