use dioxus::prelude::*;

use crate::components::IconButton;

#[allow(unused_imports)]
#[component]
pub fn Dialog(title: String, on_close: EventHandler<()>, children: Element) -> Element {
    rsx! {
        div {
            class: "flex min-w-80 flex-col gap-4 rounded-[10px] border border-border bg-surface p-6 font-sans text-fg",
            onclick: move |evt| evt.stop_propagation(),

            div { class: "flex items-center justify-between",
                span { class: "font-display text-[17px] font-bold text-fg", "{title}" }
                IconButton { onclick: move |_| on_close.call(()), "×" }
            }

            {children}
        }
    }
}
