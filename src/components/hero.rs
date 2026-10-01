use crate::components::ProjectOptions;
use dioxus::prelude::*;

#[component]
pub fn Hero() -> Element {
    rsx! {
        div { class: "flex min-h-screen flex-col bg-background font-mono text-foreground",
            main { class: "flex flex-1 items-center justify-center px-6 pb-32 pt-8 text-center",
                div { class: "flex flex-col items-center gap-8",
                    div { class: "flex flex-col items-center gap-3",
                        h1 { class: "text-5xl font-bold leading-none tracking-[-0.1em] sm:text-7xl", "KADE" }
                        p { class: "max-w-sm text-sm leading-relaxed text-foreground/60", "A Rust-powered SQL client that adapts to you, with an AI assistant built in." }
                    }
                    ProjectOptions {}
                }
            }
        }
    }
}
