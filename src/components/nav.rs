use dioxus::prelude::*;

use crate::components::status_dot::{STATUS_DOT_COLOR_CONNECTED, STATUS_DOT_COLOR_INACTIVE};

#[component]
pub fn Nav(project_name: String, connected: bool) -> Element {
    let color = if connected {
        STATUS_DOT_COLOR_CONNECTED
    } else {
        STATUS_DOT_COLOR_INACTIVE
    };
    let dot_style = format!(
        "display: inline-block; width: 0.5rem; height: 0.5rem; border-radius: 9999px; background-color: {color};"
    );
    let connection_label = if connected {
        "Connected"
    } else {
        "Disconnected"
    };

    rsx! {
        nav {
            class: "flex items-center gap-2 border-b border-foreground/10 px-4",
            style: "height: 2.5rem;",
            span {
                class: "text-sm font-medium",
                "{project_name}"
            }
            span {
                style: dot_style,
                aria_label: connection_label,
                title: connection_label,
            }
        }
    }
}
