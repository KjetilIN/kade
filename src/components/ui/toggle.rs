use dioxus::prelude::*;

/// An on/off switch with a label and a one-line description. The whole row
/// is clickable; `onchange` gets the new value.
#[component]
pub fn Toggle(
    id: String,
    label: String,
    description: String,
    checked: bool,
    onchange: EventHandler<bool>,
) -> Element {
    let track = if checked { "bg-accent" } else { "bg-fg/15" };
    let knob = if checked {
        "translate-x-4"
    } else {
        "translate-x-0"
    };
    rsx! {
        button {
            id: "{id}",
            r#type: "button",
            role: "switch",
            aria_checked: "{checked}",
            class: "flex w-full items-center justify-between gap-6 rounded-[6px] text-left",
            onclick: move |_| onchange.call(!checked),
            span { class: "flex flex-col gap-1",
                span { class: "text-[13px] font-medium text-fg", "{label}" }
                span { class: "text-[12px] text-fg-faint", "{description}" }
            }
            span { class: "flex h-5 w-9 flex-none items-center rounded-full p-0.5 transition {track}",
                span { class: "h-4 w-4 rounded-full bg-white shadow-sm transition {knob}" }
            }
        }
    }
}
