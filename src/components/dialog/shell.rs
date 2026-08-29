use dioxus::prelude::*; 


#[allow(unused_imports)]
#[component]
pub fn Dialog(title: String, on_close: EventHandler<()>, children: Element) -> Element {
    rsx! {
        div {
            class: "fixed inset-0 bg-background/80 flex items-center justify-center z-50",
            onclick: move |_| on_close.call(()),

            div {
                class: "flex flex-col gap-4 bg-background border border-foreground/20 rounded-lg p-6 min-w-80 font-mono text-foreground",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "flex justify-between items-center",
                    span { class: "text-lg font-bold", "{title}" }
                    button { class: "border-none", onclick: move |_| on_close.call(()), "×" }
                }

                {children}
            }
        }
    }
}
