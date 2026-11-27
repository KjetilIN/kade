//! A metric: one value from a query, as a stat tile, with how far it moved
//! from the params' defaults and a sparkline when the module asks for them.

use dioxus::prelude::*;

use super::View;
use crate::agent::a2ui::{line_points, svg_points};

const SPARK_WIDTH: f64 = 120.0;
const SPARK_HEIGHT: f64 = 24.0;

#[component]
pub fn MetricTile(
    label: String,
    view: View<String>,
    delta: Option<String>,
    trend: Option<Vec<f64>>,
) -> Element {
    rsx! {
        div { class: "a2ui-metric flex flex-col gap-1 rounded-[6px] border border-border bg-bg px-3 py-2.5",
            span { class: "text-[11px] text-fg-muted", "{label}" }
            match view {
                View::Loading => rsx! {
                    span { class: "h-6 w-16 animate-pulse rounded bg-fg/5" }
                },
                View::Ready(value) => rsx! {
                    span { class: "a2ui-metric-value truncate font-mono text-lg text-fg", title: "{value}", "{value}" }
                },
                View::Problem(error) => rsx! {
                    span { class: "text-[11px] text-error-text", "{error}" }
                },
            }
            if let Some(delta) = delta {
                span { class: "a2ui-metric-delta font-mono text-[11px] text-accent", "{delta}" }
            }
            if let Some(trend) = trend.filter(|values| values.len() > 1) {
                svg {
                    class: "a2ui-sparkline mt-1 h-6 w-full",
                    view_box: "0 0 {SPARK_WIDTH} {SPARK_HEIGHT}",
                    preserve_aspect_ratio: "none",
                    polyline {
                        class: "fill-none stroke-accent",
                        stroke_width: "1.5",
                        vector_effect: "non-scaling-stroke",
                        points: svg_points(&line_points(&trend, SPARK_WIDTH, SPARK_HEIGHT)),
                    }
                }
            }
        }
    }
}
