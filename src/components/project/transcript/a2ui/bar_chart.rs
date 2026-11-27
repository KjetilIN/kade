//! A bar chart: one horizontal bar per row, longest for the largest value.

use dioxus::prelude::*;

use super::View;
use crate::agent::a2ui::{Bar, DistributionData};
use crate::components::Spinner;

#[component]
pub fn BarChartView(view: View<Vec<Bar>>) -> Element {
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
        View::Ready(bars) if bars.is_empty() => rsx! {
            p { class: "text-[11px] text-fg-faint", "No rows." }
        },
        View::Ready(bars) => rsx! {
            div { class: "a2ui-bar-chart grid grid-cols-[minmax(0,auto)_minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1.5 text-xs",
                for (index, bar) in bars.into_iter().enumerate() {
                    // `contents`: the three cells sit in the parent's grid.
                    div { key: "{index}", class: "contents",
                        span { class: "max-w-[180px] truncate text-fg-muted", title: "{bar.label}", "{bar.label}" }
                        div { class: "h-3 rounded-sm bg-fg/5",
                            div {
                                class: if bar.negative { "a2ui-bar h-full rounded-sm bg-error-text/70" } else { "a2ui-bar h-full rounded-sm bg-accent" },
                                style: "width: {bar_width(bar.fraction)}%;",
                            }
                        }
                        span { class: "text-right font-mono text-fg", "{bar.value}" }
                    }
                }
            }
        },
    }
}

/// The most common values of one column, with how many there are in all.
#[component]
pub fn DistributionView(title: String, view: View<DistributionData>) -> Element {
    let (bars, summary) = match view {
        View::Ready(data) => (View::Ready(data.bars), Some(data.summary)),
        View::Loading => (View::Loading, None),
        View::Problem(error) => (View::Problem(error), None),
    };
    rsx! {
        div { class: "a2ui-distribution flex flex-col gap-2",
            div { class: "flex items-baseline justify-between gap-2 text-[11px]",
                span { class: "font-mono text-fg", "{title}" }
                if let Some(summary) = summary {
                    span { class: "text-fg-faint", "{summary}" }
                }
            }
            BarChartView { view: bars }
        }
    }
}

/// The bar's width in percent; a non-zero value always gets a sliver.
fn bar_width(fraction: f64) -> f64 {
    if fraction > 0.0 {
        (fraction * 100.0).max(1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_values_stay_visible() {
        assert!((bar_width(0.001) - 1.0).abs() < f64::EPSILON);
        assert!((bar_width(0.5) - 50.0).abs() < f64::EPSILON);
        assert!(bar_width(0.0).abs() < f64::EPSILON);
    }
}
