//! Structural checks on a module: everything that can be wrong without
//! asking the database. Messages are worded for the model, which gets them
//! back to fix its answer. Running the queries is the executor's job
//! (`ToolExecutor::check_module`).

use std::collections::BTreeSet;

use super::params::placeholders;
use super::spec::{visit, Component, Param, UiSpec, PROTOCOL_VERSION};

const MAX_QUERIES: usize = 8;
const MAX_COMPONENTS: usize = 40;
const MAX_DEPTH: usize = 4;
const MAX_CHOICE_OPTIONS: usize = 12;
const MAX_TABLE_ROWS: usize = 100;
const MAX_BARS: usize = 50;

/// Every problem with `spec`; empty when it's fine.
pub fn validate(spec: &UiSpec) -> Vec<String> {
    let mut errors = Vec::new();
    if spec.v != PROTOCOL_VERSION {
        errors.push(format!(
            "`v` is {}; the only version is {PROTOCOL_VERSION}.",
            spec.v
        ));
    }
    if spec.layout.is_empty() {
        errors.push("`layout` is empty.".to_string());
    }
    if spec.query_count() > MAX_QUERIES {
        errors.push(format!(
            "Use at most {MAX_QUERIES} queries, counting one per distinct `distribution`."
        ));
    }
    let (count, depth) = size(&spec.layout, 1);
    if count > MAX_COMPONENTS {
        errors.push(format!("Use at most {MAX_COMPONENTS} components."));
    }
    if depth > MAX_DEPTH {
        errors.push(format!("Nest components at most {MAX_DEPTH} deep."));
    }

    for (name, param) in &spec.params {
        check_param(name, param, &mut errors);
    }
    check_queries(spec, &mut errors);
    for component in &spec.layout {
        check_component(spec, component, &mut errors);
    }
    errors
}

/// Which of a query's columns components read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnUse {
    /// Every column is shown (a `table` with no `columns` list).
    pub all: bool,
    /// The columns read by name, deduplicated, in the order they first
    /// appear.
    pub columns: Vec<String>,
}

/// Per named query, the columns components read from it. Checked once the
/// query has run.
pub fn referenced_columns(spec: &UiSpec) -> Vec<(String, ColumnUse)> {
    let mut uses: Vec<(String, ColumnUse)> = spec
        .queries
        .iter()
        .map(|(name, _)| (name.clone(), ColumnUse::default()))
        .collect();
    let mut add = |query: &str, wanted: Vec<&str>, all: bool| {
        if let Some((_, used)) = uses.iter_mut().find(|(name, _)| name == query) {
            used.all |= all;
            for column in wanted {
                if !used.columns.iter().any(|seen| seen == column) {
                    used.columns.push(column.to_string());
                }
            }
        }
    };
    visit(&spec.layout, &mut |component| match component {
        Component::Metric(metric) => {
            add(&metric.query, vec![&metric.column], false);
            if let (Some(query), Some(column)) = (&metric.trend_query, &metric.trend_column) {
                add(query, vec![column], false);
            }
        }
        Component::BarChart(chart) => add(
            &chart.query,
            vec![&chart.label_column, &chart.value_column],
            false,
        ),
        Component::LineChart(chart) => {
            add(&chart.query, vec![&chart.x_column, &chart.y_column], false);
        }
        Component::Table(table) => match &table.columns {
            Some(columns) => add(
                &table.query,
                columns.iter().map(String::as_str).collect(),
                false,
            ),
            None => add(&table.query, Vec::new(), true),
        },
        _ => {}
    });
    uses
}

/// Something a component names in the schema, checked against it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaRef {
    Table(String),
    Column {
        table: String,
        column: String,
    },
    /// Two tables a foreign-key path must connect.
    Path {
        from: String,
        to: String,
    },
}

/// What the module's components name in the schema, in order.
pub fn schema_refs(spec: &UiSpec) -> Vec<SchemaRef> {
    let mut refs = Vec::new();
    visit(&spec.layout, &mut |component| match component {
        Component::SchemaTable { table } | Component::Health { table: Some(table) } => {
            refs.push(SchemaRef::Table(table.clone()));
        }
        Component::Distribution { table, column } => refs.push(SchemaRef::Column {
            table: table.clone(),
            column: column.clone(),
        }),
        Component::JoinPath { from, to } => refs.push(SchemaRef::Path {
            from: from.clone(),
            to: to.clone(),
        }),
        _ => {}
    });
    refs
}

/// How many components there are and how deep they nest.
fn size(components: &[Component], depth: usize) -> (usize, usize) {
    components
        .iter()
        .fold((0, depth), |(count, deepest), component| {
            let (inner, inner_depth) = if component.children().is_empty() {
                (0, depth)
            } else {
                size(component.children(), depth + 1)
            };
            (count + 1 + inner, deepest.max(inner_depth))
        })
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn check_param(name: &str, param: &Param, errors: &mut Vec<String>) {
    if !is_identifier(name) {
        errors.push(format!(
            "Param `{name}`: use a lowercase name like `min_total`."
        ));
    }
    match param {
        Param::Number {
            default,
            min,
            max,
            step,
            ..
        } => {
            if !(min.is_finite() && max.is_finite() && min < max) {
                errors.push(format!("Param `{name}`: `min` must be below `max`."));
            } else if !(min..=max).contains(&default) {
                errors.push(format!(
                    "Param `{name}`: `default` {default} is outside {min}..{max}."
                ));
            }
            if step.is_some_and(|step| step <= 0.0 || !step.is_finite()) {
                errors.push(format!("Param `{name}`: `step` must be above 0."));
            }
        }
        Param::Choice {
            default, options, ..
        }
        | Param::Column {
            default, options, ..
        } => {
            if options.iter().any(|option| option.trim().is_empty()) {
                errors.push(format!("Param `{name}`: an option is empty."));
            }
            if options.is_empty() || options.len() > MAX_CHOICE_OPTIONS {
                errors.push(format!(
                    "Param `{name}`: give 1 to {MAX_CHOICE_OPTIONS} options."
                ));
            } else if !options.contains(default) {
                errors.push(format!(
                    "Param `{name}`: `default` \"{default}\" isn't one of its options."
                ));
            }
        }
    }
}

fn check_queries(spec: &UiSpec, errors: &mut Vec<String>) {
    let mut used = BTreeSet::new();
    for (name, sql) in &spec.queries {
        if sql.trim().is_empty() {
            errors.push(format!("Query `{name}` is empty."));
        }
        for placeholder in placeholders(sql) {
            if spec.param(placeholder).is_none() {
                errors.push(format!(
                    "Query `{name}` uses `{{{{{placeholder}}}}}`, which isn't declared in `params`."
                ));
            }
            used.insert(placeholder);
        }
    }
    for (name, _) in &spec.params {
        if !used.contains(name.as_str()) {
            errors.push(format!(
                "Param `{name}` isn't used by any query; use it as `{{{{{name}}}}}` or drop it."
            ));
        }
    }

    let mut shown = BTreeSet::new();
    visit(&spec.layout, &mut |component| {
        shown.extend(component.queries());
    });
    for (name, _) in &spec.queries {
        if !shown.contains(name.as_str()) {
            errors.push(format!(
                "Query `{name}` isn't shown by any component; drop it."
            ));
        }
    }
}

fn check_component(spec: &UiSpec, component: &Component, errors: &mut Vec<String>) {
    // A distribution's own query depends on the schema, which the executor
    // checks (`SchemaRef::Column`).
    if !matches!(component, Component::Distribution { .. }) {
        for query in component.queries() {
            if spec.query(&query).is_none() {
                errors.push(format!(
                    "A component reads query `{query}`, which isn't in `queries`."
                ));
            }
        }
    }
    match component {
        Component::Row { children } | Component::Card { children, .. } => {
            if children.is_empty() {
                errors.push("A `row` or `card` has no children.".to_string());
            }
            for child in children {
                check_component(spec, child, errors);
            }
        }
        Component::Text { text } if text.trim().is_empty() => {
            errors.push("A `text` component is empty.".to_string());
        }
        Component::Sql { sql, .. } if sql.trim().is_empty() => {
            errors.push("A `sql` component is empty.".to_string());
        }
        Component::Sql { sql, .. } if !placeholders(sql).is_empty() => {
            errors.push(
                "A `sql` component can't use `{{params}}`: write the statement out.".to_string(),
            );
        }
        Component::SchemaTable { table } if table.trim().is_empty() => {
            errors.push("A `schema_table` has no `table`.".to_string());
        }
        Component::Table(table) if table.max_rows() == 0 || table.max_rows() > MAX_TABLE_ROWS => {
            errors.push(format!(
                "A `table`'s `max_rows` must be 1 to {MAX_TABLE_ROWS}."
            ));
        }
        Component::BarChart(chart) if chart.max_bars() == 0 || chart.max_bars() > MAX_BARS => {
            errors.push(format!(
                "A `bar_chart`'s `max_bars` must be 1 to {MAX_BARS}."
            ));
        }
        Component::Metric(metric) => check_metric(spec, metric, errors),
        Component::Distribution { table, column }
            if table.trim().is_empty() || column.trim().is_empty() =>
        {
            errors.push("A `distribution` needs a `table` and a `column`.".to_string());
        }
        Component::JoinPath { from, to } if from.trim().is_empty() || to.trim().is_empty() => {
            errors.push("A `join_path` needs `from` and `to` tables.".to_string());
        }
        Component::JoinPath { from, to } if from.trim() == to.trim() => {
            errors.push("A `join_path`'s `from` and `to` are the same table.".to_string());
        }
        Component::Choices(choices) => {
            if choices.options.is_empty() || choices.options.len() > MAX_CHOICE_OPTIONS {
                errors.push(format!(
                    "`choices` needs 1 to {MAX_CHOICE_OPTIONS} options."
                ));
            }
            if choices
                .options
                .iter()
                .any(|option| option.reply().trim().is_empty())
            {
                errors.push("A choice has an empty label.".to_string());
            }
        }
        _ => {}
    }
}

fn check_metric(spec: &UiSpec, metric: &super::spec::Metric, errors: &mut Vec<String>) {
    let uses_params = spec
        .query(&metric.query)
        .is_some_and(|sql| !placeholders(sql).is_empty());
    if metric.compare && !uses_params {
        errors.push(format!(
            "Metric `{}` compares against the defaults, but its query uses no `{{{{params}}}}`.",
            metric.label
        ));
    }
    if metric.trend_query.is_some() != metric.trend_column.is_some() {
        errors.push(format!(
            "Metric `{}`: give both `trend_query` and `trend_column`, or neither.",
            metric.label
        ));
    }
}
