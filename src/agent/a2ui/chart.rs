//! The numbers behind a bar chart: one bar per row, sized against the
//! largest value. Negative values grow from the same baseline, marked so
//! the renderer can colour them differently.

/// One bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub label: String,
    /// The value as it's shown next to the bar.
    pub value: String,
    /// Length as a share of the longest bar, 0–1.
    pub fraction: f64,
    pub negative: bool,
}

/// Bars for the first `max_bars` rows of `(label, number, shown value)`.
/// A row without a number gets an empty bar rather than disappearing, so
/// the chart still lists every row the query returned.
pub fn bars(rows: &[(String, Option<f64>, String)], max_bars: usize) -> Vec<Bar> {
    let rows = &rows[..rows.len().min(max_bars)];
    let largest = rows
        .iter()
        .filter_map(|(_, number, _)| number.map(f64::abs))
        .fold(0.0_f64, f64::max);
    rows.iter()
        .map(|(label, number, value)| {
            let number = number.unwrap_or(0.0);
            Bar {
                label: label.clone(),
                value: value.clone(),
                fraction: if largest > 0.0 {
                    number.abs() / largest
                } else {
                    0.0
                },
                negative: number < 0.0,
            }
        })
        .collect()
}

/// Points for a line over `values`, scaled into a `width` × `height` box:
/// evenly spaced left to right, the largest value at the top. A flat line
/// sits in the middle.
pub fn line_points(values: &[f64], width: f64, height: f64) -> Vec<(f64, f64)> {
    let (low, high) = values
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
            (low.min(*value), high.max(*value))
        });
    let span = high - low;
    #[allow(clippy::cast_precision_loss)]
    let step = if values.len() > 1 {
        width / (values.len() - 1) as f64
    } else {
        0.0
    };
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            #[allow(clippy::cast_precision_loss)]
            let x = if values.len() > 1 {
                step * index as f64
            } else {
                width / 2.0
            };
            let y = if span > 0.0 {
                ((value - low) / span).mul_add(-height, height)
            } else {
                height / 2.0
            };
            (x, y)
        })
        .collect()
}

/// `points` as an SVG `points` attribute.
pub fn svg_points(points: &[(f64, f64)]) -> String {
    points
        .iter()
        .map(|(x, y)| format!("{x:.2},{y:.2}"))
        .collect::<Vec<_>>()
        .join(" ")
}
