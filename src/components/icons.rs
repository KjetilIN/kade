use dioxus::prelude::*;

/// Outline hexagon brand mark. Reused for the Welcome hero, the Workspace
/// top-bar brand, and the Agent tab icon in the view switcher (same mark,
/// smaller) — deliberately one shared icon rather than near-duplicates.
#[component]
pub fn HexagonMark(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.5",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M12 2 21 7 21 17 12 22 3 17 3 7Z" }
        }
    }
}

#[component]
pub fn IconGrid(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            rect { x: "3", y: "3", width: "8", height: "8", rx: "1.5" }
            rect { x: "13", y: "3", width: "8", height: "8", rx: "1.5" }
            rect { x: "3", y: "13", width: "8", height: "8", rx: "1.5" }
            rect { x: "13", y: "13", width: "8", height: "8", rx: "1.5" }
        }
    }
}

/// Filled circle with a literal white X — error toast icon. The white stroke
/// is a hardcoded contrast mark inside the icon, not a themeable surface.
#[component]
pub fn IconDiagram(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            rect { x: "2", y: "3", width: "8", height: "6", rx: "1.5" }
            rect { x: "14", y: "15", width: "8", height: "6", rx: "1.5" }
            path { d: "M10 6h3a2 2 0 0 1 2 2v7" }
        }
    }
}

#[component]
pub fn IconErrorCircle(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "currentColor",
            circle { cx: "12", cy: "12", r: "10" }
            path {
                stroke: "#fff",
                stroke_width: "2",
                stroke_linecap: "round",
                d: "M8.5 8.5 15.5 15.5M15.5 8.5 8.5 15.5",
            }
        }
    }
}

/// Unfilled outline triangle + exclamation — warning toast icon. Deliberately
/// unfilled so it reads as visually distinct from the filled error icon.
#[component]
pub fn IconWarningTriangle(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M12 2 22 20H2Z" }
            path { d: "M12 9v4" }
            path { d: "M12 16.5h.01" }
        }
    }
}

#[component]
pub fn IconEyeOpen(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M1 12s4-7 11-7 11 7 11 7-4 7-11 7-11-7-11-7Z" }
            circle { cx: "12", cy: "12", r: "3" }
        }
    }
}

#[component]
pub fn IconEyeOff(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M1 12s4-7 11-7 11 7 11 7-4 7-11 7-11-7-11-7Z" }
            circle { cx: "12", cy: "12", r: "3" }
            path { d: "M2 2 22 22" }
        }
    }
}

#[component]
pub fn IconPlus(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "9" }
            path { d: "M12 8v8M8 12h8" }
        }
    }
}

#[component]
pub fn IconFolder(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1Z" }
        }
    }
}

#[component]
pub fn IconCheck(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M20 6 9 17l-5-5" }
        }
    }
}

/// Pencil — the "rename" / edit-name action.
#[component]
pub fn IconPencil(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M12 20h9" }
            path { d: "M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z" }
        }
    }
}

#[component]
pub fn IconSearch(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            circle { cx: "11", cy: "11", r: "7" }
            path { d: "m20 20-3.5-3.5" }
        }
    }
}

#[component]
pub fn IconChevron(class: String, open: bool) -> Element {
    let rotation = if open { "rotate-90" } else { "" };
    rsx! {
        svg {
            class: "{class} {rotation}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "m9 6 6 6-6 6" }
        }
    }
}

#[component]
pub fn IconSliders(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            path { d: "M4 7h10M18 7h2M4 17h2M10 17h10" }
            circle { cx: "16", cy: "7", r: "2" }
            circle { cx: "8", cy: "17", r: "2" }
        }
    }
}

/// Angle brackets — the composer's SQL mode icon.
#[component]
pub fn IconCodeBrackets(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M8 4 2 12l6 8" }
            path { d: "M16 4l6 8-6 8" }
        }
    }
}

/// Chevron pointing down — the composer's minimize button.
#[component]
pub fn IconChevronDown(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M6 9l6 6 6-6" }
        }
    }
}

/// Chevron pointing up — the composer's expand button.
#[component]
pub fn IconChevronUp(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M6 15l6-6 6 6" }
        }
    }
}

/// Upward arrow — the composer's Run/submit button, both expanded and
/// minimized-typing.
#[component]
pub fn IconArrowUp(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M12 19V5" }
            path { d: "M5 12l7-7 7 7" }
        }
    }
}

/// Circular refresh arrows — the schema browser's manual refresh action.
#[component]
pub fn IconRefresh(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M3 12a9 9 0 0 1 15.4-6.4L21 8" }
            path { d: "M21 3v5h-5" }
            path { d: "M21 12a9 9 0 0 1-15.4 6.4L3 16" }
            path { d: "M3 21v-5h5" }
        }
    }
}

/// Three lines of decreasing length — the Settings > General page.
#[component]
pub fn IconList(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            path { d: "M3 6h18M3 12h14M3 18h9" }
        }
    }
}

/// Sun — the Settings > Appearance page.
#[component]
pub fn IconSun(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "4" }
            path { d: "M12 2v2M12 20v2M4.2 4.2l1.4 1.4M18.4 18.4l1.4 1.4M2 12h2M20 12h2M4.2 19.8l1.4-1.4M18.4 5.6l1.4-1.4" }
        }
    }
}

/// Plug — the Settings > Providers group.
#[component]
pub fn IconPlug(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M9 2v4M15 2v4" }
            path { d: "M7 6h10v5a5 5 0 0 1-10 0Z" }
            path { d: "M12 16v6" }
        }
    }
}

/// Stacked cylinder — the Settings > Connections page.
#[component]
pub fn IconDatabase(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3Z" }
            path { d: "M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6" }
            path { d: "M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3" }
        }
    }
}

/// Keyboard — the Settings > Keymap page.
#[component]
pub fn IconKeyboard(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            rect { x: "2", y: "5", width: "20", height: "14", rx: "2" }
            path { d: "M6 9h.01M10 9h.01M14 9h.01M18 9h.01M6 13h.01M18 13h.01M9 13h6" }
        }
    }
}

/// Arrow into a tray — the results table's export menu trigger.
#[component]
pub fn IconDownload(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M12 3v12" }
            path { d: "M7 10l5 5 5-5" }
            path { d: "M4 19h16" }
        }
    }
}

/// A cross — failed tool calls and alerts.
#[component]
pub fn IconX(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2.5",
            stroke_linecap: "round",
            path { d: "M7 7l10 10M17 7 7 17" }
        }
    }
}

/// A filled square — the agent's Stop button.
#[component]
pub fn IconStop(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "currentColor",
            rect { x: "6", y: "6", width: "12", height: "12", rx: "2" }
        }
    }
}

/// A rotating ring — the only indicator that spins, so it always reads as
/// "in progress". `class` sets the size.
#[component]
pub fn Spinner(class: String) -> Element {
    rsx! {
        span {
            class: "{class} inline-block flex-none animate-spin rounded-full border-2 border-accent border-t-transparent",
            aria_hidden: "true",
        }
    }
}
