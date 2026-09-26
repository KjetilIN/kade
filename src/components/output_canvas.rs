use dioxus::prelude::*;

#[component]
pub fn OutputCanvas(output: String) -> Element {
    rsx! {
        main {
            class: "w-full",
            style: "flex: 1 1 0%; min-height: 0; overflow: auto; padding: 1rem;",
            pre {
                class: "text-sm text-foreground",
                style: "white-space: pre-wrap; overflow-wrap: anywhere;",
                "{output}"
            }
        }
    }
}
