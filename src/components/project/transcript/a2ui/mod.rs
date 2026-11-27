//! The chat's `a2ui` modules (see `agent::a2ui`): an answer is split into
//! Markdown and modules, and each module renders its controls and
//! components from the rows its queries returned. The data and actions
//! come from the project page through the `ModuleHost` context.

mod bar_chart;
mod choices;
mod error_card;
mod health;
mod join_path;
mod line_chart;
mod metric;
mod params;
mod schema_card;
mod sql_card;
mod table;

use dioxus::prelude::*;

use super::markdown_view::MarkdownText;
use crate::agent::a2ui::{
    self, chart_bars, column_numbers, distribution_data, distribution_query_name, line_data,
    metric_delta, metric_value, split, table_data, Component, Metric, ParamValues, Segment,
    TableData, TableView, UiSpec,
};
use crate::agent::message::ToolCallId;
use crate::components::{IconRefresh, IconSliders};
use crate::contexts::a2ui::ModuleHost;
use crate::db::result::{QueryOutput, TableCell};
use crate::db::schema::SchemaSnapshot;
use crate::session::a2ui::ModuleQuery;
use bar_chart::{BarChartView, DistributionView};
use choices::ChoicesView;
use error_card::ErrorCard;
use health::HealthView;
use join_path::JoinPathView;
use line_chart::LineChartView;
use metric::MetricTile;
use params::ParamBar;
use schema_card::SchemaCard;
use sql_card::SqlCard;
pub use table::TableModule;

/// What a data component shows while its query runs, once it's done, or
/// when it couldn't be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View<T> {
    Loading,
    Ready(T),
    Problem(String),
}

/// The rows the preview of the statement `call_id` waits on returned:
/// what `TableModule` shows.
pub fn preview_view(host: &ModuleHost, call_id: &ToolCallId) -> View<TableData> {
    let table = TableView {
        query: String::new(),
        columns: None,
        max_rows: None,
    };
    match host.session.preview(call_id) {
        None | Some(ModuleQuery::Loading) => View::Loading,
        Some(ModuleQuery::Failed(error)) => View::Problem(error),
        Some(ModuleQuery::Ready(QueryOutput::Table { columns, rows })) => {
            match table_data(&columns, &rows, &table) {
                Ok(data) => View::Ready(data),
                Err(error) => View::Problem(error),
            }
        }
        Some(ModuleQuery::Ready(_)) => View::Problem("The preview returned no rows.".to_string()),
    }
}

/// One answer: its Markdown, with any modules rendered in place.
/// `interactive` is whether its quick replies can still be picked.
#[component]
pub fn AnswerView(text: String, interactive: bool) -> Element {
    let segments = split(&text);
    if let [Segment::Markdown(text)] = segments.as_slice() {
        return rsx! {
            MarkdownText { text: text.clone() }
        };
    }
    rsx! {
        div { class: "flex flex-col gap-3",
            for (index, segment) in segments.into_iter().enumerate() {
                match segment {
                    Segment::Markdown(text) => rsx! {
                        MarkdownText { key: "{index}", text }
                    },
                    Segment::Module { source, spec: Ok(spec) } => rsx! {
                        UiModule { key: "{index}", source, spec, interactive }
                    },
                    Segment::Module { source, spec: Err(errors) } => rsx! {
                        ErrorCard { key: "{index}", source, errors }
                    },
                }
            }
        }
    }
}

/// A query's rows, once it has them.
#[derive(Clone, PartialEq)]
struct Rows {
    columns: Vec<String>,
    rows: Vec<Vec<TableCell>>,
}

/// Each query's state, by name, for one set of control values.
struct Data(Vec<(String, View<Rows>)>);

impl Data {
    fn new(
        host: &ModuleHost,
        spec: &UiSpec,
        values: &ParamValues,
        schema: Option<&SchemaSnapshot>,
    ) -> Self {
        Self(
            spec.all_queries(schema)
                .into_iter()
                .map(|(name, sql)| {
                    let view = match a2ui::bind(spec, &sql, values) {
                        Ok(bound) => match host.session.result(&bound) {
                            None | Some(ModuleQuery::Loading) => View::Loading,
                            Some(ModuleQuery::Failed(error)) => View::Problem(error),
                            // Columns and all, even with no rows.
                            Some(ModuleQuery::Ready(QueryOutput::Table { columns, rows })) => {
                                View::Ready(Rows { columns, rows })
                            }
                            Some(ModuleQuery::Ready(_)) => {
                                View::Problem("The query returned no result.".to_string())
                            }
                        },
                        Err(error) => View::Problem(error),
                    };
                    (name, view)
                })
                .collect(),
        )
    }

    fn has(&self, query: &str) -> bool {
        self.0.iter().any(|(name, _)| name == query)
    }

    fn rows(&self, query: &str) -> Option<&Rows> {
        match self.0.iter().find(|(name, _)| name == query) {
            Some((_, View::Ready(rows))) => Some(rows),
            _ => None,
        }
    }

    /// `show` applied to the named query's rows.
    fn view<T>(&self, query: &str, show: impl FnOnce(&Rows) -> Result<T, String>) -> View<T> {
        match self.0.iter().find(|(name, _)| name == query) {
            Some((_, View::Ready(rows))) => match show(rows) {
                Ok(value) => View::Ready(value),
                Err(error) => View::Problem(error),
            },
            Some((_, View::Loading)) => View::Loading,
            Some((_, View::Problem(error))) => View::Problem(error.clone()),
            None => View::Problem(format!("There's no query `{query}`.")),
        }
    }
}

/// What every component of one module renders from.
struct Context {
    /// At the current control values.
    data: Data,
    /// At the params' defaults, for metrics that compare.
    baseline: Data,
    interactive: bool,
}

/// One module: its title, controls and components.
#[component]
fn UiModule(source: String, spec: UiSpec, interactive: bool) -> Element {
    let Some(host) = try_use_context::<ModuleHost>() else {
        return rsx! {
            ErrorCard {
                source,
                errors: vec!["Modules can only be shown inside a project.".to_string()],
            }
        };
    };
    let values = host.session.values(&source, &spec);
    let schema = host.schema.read();
    let context = Context {
        data: Data::new(&host, &spec, &values, schema.as_ref()),
        baseline: Data::new(&host, &spec, &a2ui::defaults(&spec), schema.as_ref()),
        interactive,
    };
    let bound: Vec<String> = spec
        .all_queries(schema.as_ref())
        .iter()
        .filter_map(|(_, sql)| a2ui::bind(&spec, sql, &values).ok())
        .collect();
    let title = spec.title.clone().unwrap_or_default();

    rsx! {
        section { class: "a2ui-module flex flex-col overflow-hidden rounded-[8px] border border-border bg-surface",
            if !title.is_empty() || !bound.is_empty() {
                div { class: "flex items-center gap-2 border-b border-border px-3 py-2",
                    IconSliders { class: "h-3.5 w-3.5 flex-none text-accent" }
                    span { class: "a2ui-title min-w-0 truncate text-xs text-fg", "{title}" }
                    if !bound.is_empty() {
                        button {
                            r#type: "button",
                            class: "a2ui-refresh ml-auto flex flex-none items-center gap-1 rounded-[5px] px-1.5 py-0.5 text-[11px] text-fg-muted transition hover:bg-bg hover:text-fg",
                            title: "Run this module's queries again",
                            onclick: move |_| host.session.refresh(&bound),
                            IconRefresh { class: "h-3 w-3" }
                            "Refresh"
                        }
                    }
                }
            }
            div { class: "flex flex-col gap-3 p-3",
                if !spec.params.is_empty() {
                    ParamBar { source, params: spec.params.clone(), values }
                }
                for (index, component) in spec.layout.iter().enumerate() {
                    {render_component(component, &context, index)}
                }
            }
        }
    }
}

/// A metric, with its change from the defaults and its trend when asked.
fn render_metric(metric: &Metric, context: &Context, index: usize) -> Element {
    let data = &context.data;
    let view = data.view(&metric.query, |rows| {
        metric_value(&rows.columns, &rows.rows, metric)
    });
    let delta = if metric.compare {
        match (
            data.rows(&metric.query),
            context.baseline.rows(&metric.query),
        ) {
            (Some(current), Some(baseline)) => metric_delta(
                (&current.columns, &current.rows),
                (&baseline.columns, &baseline.rows),
                metric,
            ),
            _ => None,
        }
    } else {
        None
    };
    let trend = match (&metric.trend_query, &metric.trend_column) {
        (Some(query), Some(column)) => data
            .rows(query)
            .and_then(|rows| column_numbers(&rows.columns, &rows.rows, column).ok()),
        _ => None,
    };
    rsx! {
        MetricTile { key: "{index}", label: metric.label.clone(), view, delta, trend }
    }
}

fn render_component(component: &Component, context: &Context, index: usize) -> Element {
    let data = &context.data;
    match component {
        Component::Text { text } => rsx! {
            MarkdownText { key: "{index}", text: text.clone() }
        },
        Component::Row { children } => rsx! {
            div { key: "{index}", class: "a2ui-row flex flex-wrap gap-3 [&>*]:min-w-[140px] [&>*]:flex-1",
                for (child_index, child) in children.iter().enumerate() {
                    {render_component(child, context, child_index)}
                }
            }
        },
        Component::Card { title, children } => rsx! {
            div { key: "{index}", class: "a2ui-card flex flex-col gap-3 rounded-[6px] border border-border bg-bg p-3",
                if let Some(title) = title {
                    p { class: "font-display text-xs font-semibold text-fg", "{title}" }
                }
                for (child_index, child) in children.iter().enumerate() {
                    {render_component(child, context, child_index)}
                }
            }
        },
        Component::Metric(metric) => render_metric(metric, context, index),
        Component::BarChart(chart) => {
            let view = data.view(&chart.query, |rows| {
                chart_bars(&rows.columns, &rows.rows, chart)
            });
            rsx! {
                BarChartView { key: "{index}", view }
            }
        }
        Component::LineChart(chart) => {
            let view = data.view(&chart.query, |rows| {
                line_data(&rows.columns, &rows.rows, chart)
            });
            rsx! {
                LineChartView { key: "{index}", view }
            }
        }
        Component::Distribution { table, column } => {
            let name = distribution_query_name(table, column);
            // No implied query: the schema has no such table.
            let view = if data.has(&name) {
                data.view(&name, |rows| distribution_data(&rows.columns, &rows.rows))
            } else {
                View::Problem(format!("There's no column {column} on {table}."))
            };
            rsx! {
                DistributionView { key: "{index}", title: format!("{table}.{column}"), view }
            }
        }
        Component::Table(table) => {
            let view = data.view(&table.query, |rows| {
                table_data(&rows.columns, &rows.rows, table)
            });
            rsx! {
                TableModule { key: "{index}", view }
            }
        }
        Component::Sql { sql, title } => rsx! {
            SqlCard { key: "{index}", sql: sql.clone(), title: title.clone() }
        },
        Component::SchemaTable { table } => rsx! {
            SchemaCard { key: "{index}", table: table.clone() }
        },
        Component::Health { table } => rsx! {
            HealthView { key: "{index}", table: table.clone(), interactive: context.interactive }
        },
        Component::JoinPath { from, to } => rsx! {
            JoinPathView { key: "{index}", from: from.clone(), to: to.clone() }
        },
        Component::Choices(choices) => rsx! {
            ChoicesView { key: "{index}", choices: choices.clone(), interactive: context.interactive }
        },
    }
}
