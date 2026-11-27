//! What each data component shows, from its query's rows: the pure half of
//! the renderers, so it can be tested without a UI. Errors are worded for
//! the user, since they appear in the chat.

use super::chart::{bars, Bar};
use super::format::{format_number, format_value};
use super::spec::{BarChart, LineChart, Metric, TableView};
use crate::db::result::TableCell;

/// A `table` component's cells, as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableData {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Rows left out to stay within `max_rows`.
    pub hidden: usize,
}

fn column_index(columns: &[String], name: &str) -> Result<usize, String> {
    columns
        .iter()
        .position(|column| column == name)
        .ok_or_else(|| format!("The query has no column `{name}`."))
}

/// The metric's value, formatted.
pub fn metric_value(
    columns: &[String],
    rows: &[Vec<TableCell>],
    metric: &Metric,
) -> Result<String, String> {
    let index = column_index(columns, &metric.column)?;
    let cell = rows
        .get(metric.row)
        .and_then(|row| row.get(index))
        .ok_or_else(|| format!("The query returned no row {}.", metric.row + 1))?;
    Ok(format_value(
        cell.display(),
        cell.number(),
        metric.format,
        metric.prefix.as_deref(),
        metric.suffix.as_deref(),
    ))
}

/// One bar per row, up to the chart's limit.
pub fn chart_bars(
    columns: &[String],
    rows: &[Vec<TableCell>],
    chart: &BarChart,
) -> Result<Vec<Bar>, String> {
    let label = column_index(columns, &chart.label_column)?;
    let value = column_index(columns, &chart.value_column)?;
    let points: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            let (label, value) = (row.get(label)?, row.get(value)?);
            let number = value.number();
            let shown = format_value(value.display(), number, chart.format, None, None);
            Some((label.display().to_string(), number, shown))
        })
        .collect();
    Ok(bars(&points, chart.max_bars()))
}

/// The table's chosen columns (all when none are named), up to its row
/// limit.
pub fn table_data(
    columns: &[String],
    rows: &[Vec<TableCell>],
    table: &TableView,
) -> Result<TableData, String> {
    let picked: Vec<usize> = match &table.columns {
        Some(names) => names
            .iter()
            .map(|name| column_index(columns, name))
            .collect::<Result<_, _>>()?,
        None => (0..columns.len()).collect(),
    };
    let shown = rows.len().min(table.max_rows());
    Ok(TableData {
        columns: picked.iter().map(|&index| columns[index].clone()).collect(),
        rows: rows[..shown]
            .iter()
            .map(|row| {
                picked
                    .iter()
                    .map(|&index| {
                        row.get(index)
                            .map_or_else(String::new, |cell| cell.display().to_string())
                    })
                    .collect()
            })
            .collect(),
        hidden: rows.len() - shown,
    })
}

/// How far the metric moved from its value at the params' defaults, e.g.
/// `+120 vs default`. `None` when either value isn't a number or it
/// didn't move.
pub fn metric_delta(
    current: (&[String], &[Vec<TableCell>]),
    baseline: (&[String], &[Vec<TableCell>]),
    metric: &Metric,
) -> Option<String> {
    let number = |(columns, rows): (&[String], &[Vec<TableCell>])| {
        let index = column_index(columns, &metric.column).ok()?;
        rows.get(metric.row)?.get(index)?.number()
    };
    let change = number(current)? - number(baseline)?;
    if change.abs() < f64::EPSILON {
        return None;
    }
    let amount = format_number(change.abs(), metric.format);
    let sign = if change > 0.0 { '+' } else { '−' };
    Some(format!("{sign}{amount} vs default"))
}

/// One column's numbers, in row order, for a sparkline. Rows without a
/// number are skipped.
pub fn column_numbers(
    columns: &[String],
    rows: &[Vec<TableCell>],
    column: &str,
) -> Result<Vec<f64>, String> {
    let index = column_index(columns, column)?;
    Ok(rows
        .iter()
        .filter_map(|row| row.get(index)?.number())
        .collect())
}

/// A `line_chart`'s values with the labels around it.
#[derive(Debug, Clone, PartialEq)]
pub struct LineData {
    pub values: Vec<f64>,
    pub first: String,
    pub last: String,
    pub low: String,
    pub high: String,
}

pub fn line_data(
    columns: &[String],
    rows: &[Vec<TableCell>],
    chart: &LineChart,
) -> Result<LineData, String> {
    let x = column_index(columns, &chart.x_column)?;
    let y = column_index(columns, &chart.y_column)?;
    // (x as shown, y, y as shown): the y cells' own text labels the range
    // in the plain format.
    let points: Vec<(&str, f64, &str)> = rows
        .iter()
        .filter_map(|row| {
            let cell = row.get(y)?;
            Some((row.get(x)?.display(), cell.number()?, cell.display()))
        })
        .collect();
    let extreme = |pick: fn(f64, f64) -> bool| {
        points
            .iter()
            .copied()
            .reduce(|best, point| if pick(point.1, best.1) { point } else { best })
            .map_or_else(String::new, |(_, value, shown)| {
                format_value(shown, Some(value), chart.format, None, None)
            })
    };
    let label = |point: Option<&(&str, f64, &str)>| {
        point.map_or_else(String::new, |(x, _, _)| (*x).to_string())
    };
    Ok(LineData {
        first: label(points.first()),
        last: label(points.last()),
        low: extreme(|value, best| value < best),
        high: extreme(|value, best| value > best),
        values: points.iter().map(|(_, value, _)| *value).collect(),
    })
}

/// A `distribution`'s bars, from its implied query (`value`, `count`,
/// `distinct_values`, `total`).
#[derive(Debug, Clone, PartialEq)]
pub struct DistributionData {
    pub bars: Vec<Bar>,
    /// e.g. `20 of 143 distinct values · 5,000 rows`.
    pub summary: String,
}

pub fn distribution_data(
    columns: &[String],
    rows: &[Vec<TableCell>],
) -> Result<DistributionData, String> {
    let chart = BarChart {
        query: String::new(),
        label_column: "value".to_string(),
        value_column: "count".to_string(),
        format: None,
        max_bars: None,
    };
    if rows.is_empty() {
        return Ok(DistributionData {
            bars: Vec::new(),
            summary: "No rows.".to_string(),
        });
    }
    let bars = chart_bars(columns, rows, &chart)?;
    let first = |column: &str| -> Result<f64, String> {
        let index = column_index(columns, column)?;
        Ok(rows[0]
            .get(index)
            .and_then(TableCell::number)
            .unwrap_or(0.0))
    };
    let (distinct, total) = (first("distinct_values")?, first("total")?);
    let count = |value: f64| format_number(value, None);
    Ok(DistributionData {
        summary: format!(
            "{} of {} distinct values · {} rows",
            bars.len(),
            count(distinct),
            count(total)
        ),
        bars,
    })
}
