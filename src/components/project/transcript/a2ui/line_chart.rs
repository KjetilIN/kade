//! A line chart over a query's rows, labelled with its first and last x
//! values and its lowest and highest y values.

use dioxus::prelude::*;

use super::View;
use crate::agent::a2ui::{line_points, svg_points, LineData};
use crate::components::Spinner;

const WIDTH: f64 = 400.0;
const HEIGHT: f64 = 120.0;

#[component]
pub fn LineChartView(view: View<LineData>) -> Element {
    match view {
        View::Loading => rsx! {
            div { class: "flex items-center gap-2 text-[11px] text-fg-muted",
                Spinner { class: "h-3 w-3" }
                "Loading…"
            }
        },
        View::Problem(error) => rsx! {
            p { class: "text-[11px] text-error-text", "{error}" }
        },
        View::Ready(data) if data.values.len() < 2 => rsx! {
            p { class: "text-[11px] text-fg-faint", "Not enough rows for a line." }
        },
        View::Ready(data) => {
            let points = line_points(&data.values, WIDTH, HEIGHT);
            let line = svg_points(&points);
            let area = format!("0,{HEIGHT} {line} {WIDTH},{HEIGHT}");
            rsx! {
                div { class: "a2ui-line-chart flex gap-2 text-[11px]",
                    div { class: "flex flex-col justify-between py-0.5 text-right font-mono text-fg-faint",
                        span { "{data.high}" }
                        span { "{data.low}" }
                    }
                    div { class: "flex min-w-0 flex-1 flex-col gap-1",
                        svg {
                            class: "h-28 w-full rounded-sm bg-fg/[0.03]",
                            view_box: "0 0 {WIDTH} {HEIGHT}",
                            preserve_aspect_ratio: "none",
                            polygon { class: "fill-accent/15", points: "{area}" }
                            polyline {
                                class: "a2ui-line fill-none stroke-accent",
                                stroke_width: "2",
                                vector_effect: "non-scaling-stroke",
                                points: "{line}",
                            }
                        }
                        div { class: "flex justify-between gap-2 font-mono text-fg-faint",
                            span { class: "truncate", "{data.first}" }
                            span { class: "truncate", "{data.last}" }
                        }
                    }
                }
            }
        }
    }
}
