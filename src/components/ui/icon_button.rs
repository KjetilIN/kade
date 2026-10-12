use dioxus::prelude::*;

/// An unstyled icon/text-only button (e.g. a dialog's "×" dismiss control).
/// Always `type="button"` since it is never meant to submit a form.
#[component]
pub fn IconButton(
    aria_label: Option<String>,
    onclick: EventHandler<MouseEvent>,
    children: Element,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "border-none text-fg-faint transition hover:text-fg",
            aria_label,
            onclick: move |event| onclick.call(event),
            {children}
        }
    }
}
