use dioxus::prelude::*;

#[component]
pub fn Nav(project_name: String, connected: bool) -> Element {
    let dot_style = if connected {
        "display: inline-block; width: 0.5rem; height: 0.5rem; border-radius: 9999px; background-color: #22c55e;"
    } else {
        "display: inline-block; width: 0.5rem; height: 0.5rem; border-radius: 9999px; background-color: #6b7280;"
    };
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
