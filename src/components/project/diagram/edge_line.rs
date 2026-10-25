//! One relation line on the diagram, with its end markers and (with the
//! relations overlay on) its observed cardinality.

use dioxus::prelude::*;

use crate::state::diagram::Point;

/// How far above a line's middle its cardinality label sits, in px.
const LABEL_LIFT: f64 = 6.0;

/// How a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeStyle {
    /// It touches the focus, or joins two selected tables.
    Lit,
    /// It's on the agent's join path.
    Path,
    /// Something else is in focus, or the line is filtered out.
    Faded,
    Normal,
}

impl EdgeStyle {
    pub const fn stroke_class(self) -> &'static str {
        match self {
            Self::Lit => "stroke-accent",
            Self::Path => "stroke-success",
            Self::Faded => "stroke-border",
            Self::Normal => "stroke-fg-faint",
        }
    }

    pub const fn stroke_width(self) -> &'static str {
        match self {
            Self::Lit | Self::Path => "2",
            Self::Faded | Self::Normal => "1.25",
        }
    }
}

impl EdgeStyle {
    /// `lit` beats `on_path`; otherwise a line fades when `faded` (something
    /// else has the attention).
    pub const fn pick(lit: bool, on_path: bool, faded: bool) -> Self {
        if lit {
            Self::Lit
        } else if on_path {
            Self::Path
        } else if faded {
            Self::Faded
        } else {
            Self::Normal
        }
    }
}

/// Where a label goes for a line from `from` to `to`.
pub fn label_position(from: Point, to: Point) -> Point {
    Point {
        x: f64::midpoint(from.x, to.x),
        y: f64::midpoint(from.y, to.y) - LABEL_LIFT,
    }
}

#[component]
pub fn EdgeLine(
    id: String,
    from_key: String,
    to_key: String,
    path: String,
    markers: String,
    edge_style: EdgeStyle,
    on_path: bool,
    /// The cardinality label and where it goes.
    label: Option<(String, Point)>,
) -> Element {
    rsx! {
        g {
            "data-edge": "{id}",
            "data-from": "{from_key}",
            "data-to": "{to_key}",
            "data-path": on_path,
            class: "{edge_style.stroke_class()}",
            fill: "none",
            stroke_width: "{edge_style.stroke_width()}",
            stroke_linecap: "round",
            path { d: "{path}" }
            path { d: "{markers}" }
            if let Some((label, mid)) = label {
                text {
                    class: "fill-fg-muted",
                    "data-cardinality": "{label}",
                    stroke: "none",
                    x: "{mid.x}",
                    y: "{mid.y}",
                    text_anchor: "middle",
                    font_size: "10",
                    "{label}"
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    #[test]
    fn labels_sit_just_above_the_middle() {
        let mid = label_position(Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 40.0 });
        assert_eq!(mid, Point { x: 50.0, y: 14.0 });
    }

    #[test]
    fn highlighted_lines_are_thicker() {
        assert_eq!(EdgeStyle::Lit.stroke_width(), "2");
        assert_eq!(EdgeStyle::Path.stroke_width(), "2");
        assert_eq!(EdgeStyle::Normal.stroke_width(), "1.25");
        assert_eq!(EdgeStyle::Faded.stroke_class(), "stroke-border");
    }

    #[test]
    fn lit_beats_path_beats_faded() {
        assert_eq!(EdgeStyle::pick(true, true, true), EdgeStyle::Lit);
        assert_eq!(EdgeStyle::pick(false, true, true), EdgeStyle::Path);
        assert_eq!(EdgeStyle::pick(false, false, true), EdgeStyle::Faded);
        assert_eq!(EdgeStyle::pick(false, false, false), EdgeStyle::Normal);
    }
}
