use crate::components::{HexagonMark, ProjectOptions};
use dioxus::prelude::*;

#[component]
pub fn Hero() -> Element {
    let version = env!("CARGO_PKG_VERSION");

    rsx! {
        div { class: "flex min-h-screen flex-col bg-bg text-fg",
            main { class: "flex flex-1 flex-col items-center justify-center gap-8 px-6 text-center",
                div { class: "flex flex-col items-center gap-3",
                    HexagonMark { class: "h-11 w-11 text-accent" }
                    h1 { class: "font-display text-[28px] font-bold leading-none text-fg", "kade" }
                    p { class: "max-w-sm text-[13px] leading-relaxed text-fg-faint", "A Rust-powered SQL client that adapts to you, with an AI assistant built in." }
                }
                ProjectOptions {}
            }
            footer {
                id: "app-version",
                class: "border-t border-border px-6 py-3 text-center text-[11px] text-fg-faint",
                "v{version}"
            }
        }
    }
}
