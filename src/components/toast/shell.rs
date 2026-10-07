use super::host::{Toast, ToastSeverity};
use crate::components::{IconErrorCircle, IconWarningTriangle};
use dioxus::prelude::*;

impl ToastSeverity {
    fn border_class(self) -> &'static str {
        match self {
            ToastSeverity::Error => "border-error-border",
            ToastSeverity::Warning => "border-accent-border",
        }
    }

    fn icon_class(self) -> &'static str {
        match self {
            ToastSeverity::Error => "text-error",
            ToastSeverity::Warning => "text-accent",
        }
    }
}

#[component]
pub fn ToastCard(toast: Toast, on_dismiss: EventHandler<u64>) -> Element {
    let animation = if toast.dismissing {
        "animate-toast-out"
    } else {
        "animate-toast-in"
    };
    let class = format!(
        "pointer-events-auto flex min-w-[400px] items-start gap-3 rounded-[9px] border bg-surface px-[14px] py-[11px] font-sans text-fg shadow-lg {animation} {}",
        toast.severity.border_class()
    );

    rsx! {
        div {
            class: "{class}",
            {match toast.severity {
                ToastSeverity::Error => rsx! { IconErrorCircle { class: "h-4 w-4 flex-shrink-0 {toast.severity.icon_class()}" } },
                ToastSeverity::Warning => rsx! { IconWarningTriangle { class: "h-4 w-4 flex-shrink-0 {toast.severity.icon_class()}" } },
            }}
            span { class: "flex-1 text-sm leading-relaxed", "{toast.message}" }
            button {
                class: "border-none text-sm leading-relaxed text-fg-faint transition hover:text-fg",
                onclick: move |_| on_dismiss.call(toast.id),
                "×"
            }
        }
    }
}
