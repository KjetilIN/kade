//! The app's stylesheets, linked once per window.

use dioxus::prelude::*;

const MAIN_CSS: Asset = asset!("/assets/styling/main.css");
const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

/// Links the hand-written and the compiled Tailwind stylesheets. Each
/// native window has its own document, so each window's root renders this.
#[component]
pub fn Stylesheets() -> Element {
    rsx! {
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        document::Link { rel: "stylesheet", href: TAILWIND_CSS }
    }
}
