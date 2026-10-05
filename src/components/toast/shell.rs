use super::host::{Toast, ToastSeverity};
use dioxus::prelude::*;

impl ToastSeverity {
    fn accent_class(self) -> &'static str {
        match self {
            ToastSeverity::Error => "border-l-4 border-l-error",
            ToastSeverity::Warning => "border-l-4 border-l-warning",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            ToastSeverity::Error => "✖",
            ToastSeverity::Warning => "⚠",
        }
    }

    fn icon_class(self) -> &'static str {
        match self {
            ToastSeverity::Error => "text-error",
            ToastSeverity::Warning => "text-warning",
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
        "pointer-events-auto flex max-w-sm items-start gap-3 rounded-lg border border-foreground/20 bg-background p-4 font-mono text-foreground {animation} {}",
        toast.severity.accent_class()
    );

    rsx! {
        div {
            class: "{class}",
            span { class: "text-sm leading-relaxed {toast.severity.icon_class()}", "{toast.severity.icon()}" }
            span { class: "flex-1 text-sm leading-relaxed", "{toast.message}" }
            button {
                class: "border-none text-sm leading-relaxed text-foreground/60 transition hover:text-foreground",
                onclick: move |_| on_dismiss.call(toast.id),
                "×"
            }
        }
    }
}
