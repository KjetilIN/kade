//! The dimmed full-window layer behind a modal; a click on it closes the
//! modal.

use dioxus::prelude::*;

const BACKDROP_CLASS: &str = "fixed inset-0 z-50 flex items-center justify-center bg-backdrop/72";
const PADDED_BACKDROP_CLASS: &str =
    "fixed inset-0 z-50 flex items-center justify-center bg-backdrop/72 p-4";

#[component]
pub fn Backdrop(
    on_close: EventHandler<()>,
    /// Keeps the modal off the window's edges.
    #[props(default)]
    padded: bool,
    children: Element,
) -> Element {
    rsx! {
        div {
            class: if padded { PADDED_BACKDROP_CLASS } else { BACKDROP_CLASS },
            onclick: move |_| on_close.call(()),
            {children}
        }
    }
}
