//! The stroked icons the diagram's toolbar, menus and panels use.

use dioxus::prelude::*;

use super::style::MENU_ICON;
use crate::components::{IconCodeBrackets, StrokeIcon};

/// Two crow's feet facing each other: the relations overlay.
pub const RELATIONS_ICON: &str = "M3 7l5 5-5 5M21 7l-5 5 5 5M8 12h8";
/// Three linked nodes: auto-layout.
pub const LAYOUT_ICON: &str = "M4 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0M16 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0M10 18a2 2 0 1 0 4 0a2 2 0 1 0-4 0M8 6h8M7 8l4 8M17 8l-4 8";
/// A bin with a lid: delete.
pub const TRASH_ICON: &str = "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3";
/// A page with lines: notes.
pub const NOTE_ICON: &str = "M7 3h7l4 4v14H7zM10 11h5M10 15h4";
/// A table outline: the side panel's header.
pub const TABLE_ICON: &str = "M4 5h16v14H4zM4 10h16M10 10v9";
/// Four corners: fit to view.
pub const FIT_ICON: &str = "M4 9V5a1 1 0 0 1 1-1h4M15 4h4a1 1 0 0 1 1 1v4M20 15v4a1 1 0 0 1-1 1h-4M9 20H5a1 1 0 0 1-1-1v-4";
pub const MINUS_ICON: &str = "M5 12h14";
pub const PLUS_ICON: &str = "M12 5v14M5 12h14";
pub const CLOSE_ICON: &str = "M6 6l12 12M18 6 6 18";
const LINK_ICON: &str = "M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7";
const ALERT_ICON: &str = "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 8v4.5M12 16h.01";
const ROWS_ICON: &str =
    "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM4 9h16M9 9v11";

/// A stroked 24×24 icon for a menu item or toolbar button.
#[component]
pub fn ToolIcon(
    path: &'static str,
    #[props(default = "h-4 w-4 flex-none".to_string())] class: String,
) -> Element {
    rsx! {
        StrokeIcon { class, stroke_width: "1.75",
            path { d: path }
        }
    }
}

/// A question the selection menu suggests asking about the selected
/// tables (#212).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskPreset {
    Relate,
    Join,
    Oddities,
    SampleRows,
}

impl AskPreset {
    pub const ALL: [Self; 4] = [Self::Relate, Self::Join, Self::Oddities, Self::SampleRows];

    /// The menu item's text.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Relate => "Explain how these relate",
            Self::Join => "Write a query joining these",
            Self::Oddities => "What's missing or odd here?",
            Self::SampleRows => "Show sample rows",
        }
    }

    /// What's sent to the agent.
    pub const fn prompt(self) -> &'static str {
        match self {
            Self::Relate => "Explain how these tables relate to each other.",
            Self::Join => {
                "Write a query that joins these tables, and explain the join conditions."
            }
            Self::Oddities => {
                "Look at these tables: is anything missing, inconsistent or odd in how they're modelled?"
            }
            Self::SampleRows => "Show a few sample rows from each of these tables.",
        }
    }
}

/// The icon in front of a suggested question.
#[component]
pub fn PresetIcon(preset: AskPreset) -> Element {
    match preset {
        AskPreset::Relate => rsx! {
            ToolIcon { class: MENU_ICON, path: LINK_ICON }
        },
        AskPreset::Join => rsx! {
            IconCodeBrackets { class: MENU_ICON }
        },
        AskPreset::Oddities => rsx! {
            ToolIcon { class: MENU_ICON, path: ALERT_ICON }
        },
        AskPreset::SampleRows => rsx! {
            ToolIcon { class: MENU_ICON, path: ROWS_ICON }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_have_distinct_labels_and_full_sentence_prompts() {
        let labels: std::collections::HashSet<_> =
            AskPreset::ALL.iter().map(|preset| preset.label()).collect();
        assert_eq!(labels.len(), AskPreset::ALL.len());
        for preset in AskPreset::ALL {
            assert!(preset.prompt().ends_with(['.', '?']), "{preset:?}");
        }
    }
}
