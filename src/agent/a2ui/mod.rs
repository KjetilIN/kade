//! kade's agent-to-UI protocol: the agent answers with fenced `a2ui`
//! blocks of JSON next to its prose, and the chat renders each block as an
//! interactive module (metrics, charts, tables, SQL cards, quick replies).
//!
//! Inspired by Google's A2UI (a declarative catalog the model picks from,
//! data bound from a data model rather than typed by the model, actions
//! sent back as the next user turn, and a validate → feedback → fix loop),
//! but not wire-compatible with it: one JSON document per block with a
//! nested layout, since kade neither streams nor renders across processes.
//! See `docs/a2ui.md`.
//!
//! Every value a module shows comes from the database: modules hold
//! read-only `SELECT`s, which the app runs itself. This module is pure —
//! parsing, checking, binding params and the numbers behind the
//! renderers; the markup lives in `components::project::transcript::a2ui`.

mod chart;
mod data;
mod format;
mod health;
mod join;
mod params;
mod parse;
mod prompt;
mod spec;
#[cfg(test)]
mod tests;
mod validate;

pub use chart::{line_points, svg_points, Bar};
pub use data::{
    chart_bars, column_numbers, distribution_data, line_data, metric_delta, metric_value,
    table_data, DistributionData, LineData, TableData,
};
pub use format::format_number;
pub use health::{health_report, HealthRow};
pub use join::join_view;
pub use params::{bind, defaults, slider_step, ParamValue, ParamValues};
pub use parse::{split, Segment, FENCE_LANGUAGE};
pub use prompt::UI_PROMPT;
pub use spec::{distribution_query_name, Choices, Component, Metric, Param, TableView, UiSpec};
pub use validate::{referenced_columns, schema_refs, ColumnUse, SchemaRef};

/// The feedback the model gets when its answer's modules didn't check out,
/// so it can send the answer again with the blocks fixed.
pub fn feedback(errors: &[String]) -> String {
    let list = errors
        .iter()
        .map(|error| format!("- {error}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Your answer's ```{FENCE_LANGUAGE} blocks have problems, so the user hasn't seen it yet:\n\
         {list}\n\
         Send the whole answer again with the blocks fixed. Don't mention this check."
    )
}
