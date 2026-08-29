use crate::components::ProjectOptions;
use dioxus::prelude::*;

#[component]
pub fn Hero() -> Element {
    rsx! {
        div { class: "flex flex-col items-center justify-center h-screen gap-4 font-mono text-foreground",
            span { class: "text-2xl", "Kade - SQL Client" }
            ProjectOptions {}
        }
    }
}
