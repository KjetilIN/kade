//! The protocol's types: one module is a `UiSpec`, read from the JSON in
//! one `a2ui` block.

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};

use crate::db::schema::{resolve_tables, SchemaSnapshot};
use crate::sql::ident::{qualified_table_identifier, quote_identifier};

/// The only version there is; a module states it as `"v": 1`.
pub const PROTOCOL_VERSION: u32 = 1;

/// One module: a title, the controls the user can adjust, the queries the
/// app runs, and the components laid out top to bottom.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiSpec {
    pub v: u32,
    #[serde(default)]
    pub title: Option<String>,
    /// In the order the model wrote them, which is the order the controls
    /// are shown in.
    #[serde(default, deserialize_with = "ordered")]
    pub params: Vec<(String, Param)>,
    /// Read-only SQL by name. `{{param}}` placeholders are bound to the
    /// params' current values before a query runs.
    #[serde(default, deserialize_with = "ordered")]
    pub queries: Vec<(String, String)>,
    pub layout: Vec<Component>,
}

impl UiSpec {
    pub fn param(&self, name: &str) -> Option<&Param> {
        lookup(&self.params, name)
    }

    pub fn query(&self, name: &str) -> Option<&str> {
        lookup(&self.queries, name).map(String::as_str)
    }

    /// The named queries plus the ones components imply (a `distribution`
    /// counts its column's values), in that order. A distribution whose
    /// table `schema` doesn't have implies none; without a schema, none do.
    pub fn all_queries(&self, schema: Option<&SchemaSnapshot>) -> Vec<(String, String)> {
        let mut queries = self.queries.clone();
        visit(&self.layout, &mut |component| {
            if let Component::Distribution { table, column } = component {
                let name = distribution_query_name(table, column);
                let sql = schema.and_then(|schema| distribution_sql(schema, table, column));
                if let Some(sql) = sql {
                    if !queries.iter().any(|(existing, _)| *existing == name) {
                        queries.push((name, sql));
                    }
                }
            }
        });
        queries
    }

    /// How many distinct queries the module runs: the named ones plus one
    /// per distinct distribution.
    pub fn query_count(&self) -> usize {
        let mut distributions = Vec::new();
        visit(&self.layout, &mut |component| {
            if let Component::Distribution { table, column } = component {
                let name = distribution_query_name(table, column);
                if !distributions.contains(&name) {
                    distributions.push(name);
                }
            }
        });
        self.queries.len() + distributions.len()
    }
}

/// Every component in `components`, depth first.
pub fn visit<'a>(components: &'a [Component], f: &mut impl FnMut(&'a Component)) {
    for component in components {
        f(component);
        visit(component.children(), f);
    }
}

/// The name of the query a `distribution` implies. Not an identifier, so
/// it can't clash with a query the model named.
pub fn distribution_query_name(table: &str, column: &str) -> String {
    format!("distribution:{table}.{column}")
}

/// The 20 most common values of `table.column`, with how many distinct
/// values and rows there are in all. Built by the app: the table is
/// resolved against `schema` (as `resolve_tables` reads names) and its
/// schema, table and column are quoted as identifiers separately, so a
/// dot inside a name stays part of it. `None` when no single table matches.
pub fn distribution_sql(schema: &SchemaSnapshot, table: &str, column: &str) -> Option<String> {
    let found = resolve_tables(schema, table);
    let [(schema_name, info)] = found.as_slice() else {
        return None;
    };
    let table = qualified_table_identifier(schema_name, &info.name);
    let column = quote_identifier(column.trim());
    Some(format!(
        "SELECT {column}::text AS value, COUNT(*)::float8 AS count, \
         COUNT(*) OVER ()::float8 AS distinct_values, SUM(COUNT(*)) OVER ()::float8 AS total \
         FROM {table} GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 20"
    ))
}

fn lookup<'a, T>(entries: &'a [(String, T)], name: &str) -> Option<&'a T> {
    entries
        .iter()
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// A value the user adjusts with a control above the module.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Param {
    /// A slider.
    Number {
        label: String,
        default: f64,
        min: f64,
        max: f64,
        #[serde(default)]
        step: Option<f64>,
    },
    /// Chips; bound as a quoted SQL string.
    Choice {
        label: String,
        default: String,
        options: Vec<String>,
    },
    /// Chips; bound as a quoted identifier, e.g. the column to sort by.
    Column {
        label: String,
        default: String,
        options: Vec<String>,
    },
}

/// One piece of a module's layout.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Component {
    /// Inline Markdown.
    Text {
        text: String,
    },
    /// Children side by side, wrapping when there's no room.
    Row {
        children: Vec<Self>,
    },
    /// Children in a bordered box.
    Card {
        #[serde(default)]
        title: Option<String>,
        children: Vec<Self>,
    },
    Metric(Metric),
    BarChart(BarChart),
    Table(TableView),
    /// A statement the user can open in the editor or run there.
    Sql {
        sql: String,
        #[serde(default)]
        title: Option<String>,
    },
    /// A table's columns and keys, from the schema.
    SchemaTable {
        table: String,
    },
    Choices(Choices),
    LineChart(LineChart),
    /// The most common values of one column.
    Distribution {
        table: String,
        column: String,
    },
    /// Data-quality issues from the latest profile, for one table or all.
    Health {
        #[serde(default)]
        table: Option<String>,
    },
    /// The shortest foreign-key path between two tables.
    JoinPath {
        from: String,
        to: String,
    },
}

impl Component {
    pub fn children(&self) -> &[Self] {
        match self {
            Self::Row { children } | Self::Card { children, .. } => children,
            _ => &[],
        }
    }

    /// The queries this component shows, by name.
    pub fn queries(&self) -> Vec<String> {
        match self {
            Self::Metric(metric) => std::iter::once(metric.query.clone())
                .chain(metric.trend_query.clone())
                .collect(),
            Self::BarChart(chart) => vec![chart.query.clone()],
            Self::LineChart(chart) => vec![chart.query.clone()],
            Self::Table(table) => vec![table.query.clone()],
            Self::Distribution { table, column } => vec![distribution_query_name(table, column)],
            _ => Vec::new(),
        }
    }
}

/// One value from a query, as a stat tile.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Metric {
    pub label: String,
    pub query: String,
    pub column: String,
    /// Which row the value is in.
    #[serde(default)]
    pub row: usize,
    #[serde(default)]
    pub format: Option<Format>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
    /// Also show the change from the value at the params' defaults.
    #[serde(default)]
    pub compare: bool,
    /// A query whose `trend_column` is drawn as a sparkline under the value.
    #[serde(default)]
    pub trend_query: Option<String>,
    #[serde(default)]
    pub trend_column: Option<String>,
}

/// One bar per row: a label column and a numeric value column.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BarChart {
    pub query: String,
    pub label_column: String,
    pub value_column: String,
    #[serde(default)]
    pub format: Option<Format>,
    #[serde(default)]
    pub max_bars: Option<usize>,
}

impl BarChart {
    pub const DEFAULT_MAX_BARS: usize = 20;

    pub fn max_bars(&self) -> usize {
        self.max_bars.unwrap_or(Self::DEFAULT_MAX_BARS)
    }
}

/// A line over the rows, in the order the query returns them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LineChart {
    pub query: String,
    pub x_column: String,
    pub y_column: String,
    #[serde(default)]
    pub format: Option<Format>,
}

/// A query's rows as a small table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TableView {
    pub query: String,
    /// Which columns to show, in order; all of them when left out.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    #[serde(default)]
    pub max_rows: Option<usize>,
}

impl TableView {
    pub const DEFAULT_MAX_ROWS: usize = 20;

    pub fn max_rows(&self) -> usize {
        self.max_rows.unwrap_or(Self::DEFAULT_MAX_ROWS)
    }
}

/// Quick replies: picking one sends it as the user's next message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Choices {
    #[serde(default)]
    pub prompt: Option<String>,
    pub options: Vec<Choice>,
    /// Pick several, then send them together.
    #[serde(default)]
    pub multi: bool,
    #[serde(default)]
    pub submit_label: Option<String>,
    /// Add a text field for an answer of the user's own.
    #[serde(default)]
    pub allow_other: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Choice {
    pub label: String,
    /// What's sent when this is picked; the label when left out.
    #[serde(default)]
    pub reply: Option<String>,
}

impl Choice {
    pub fn reply(&self) -> &str {
        self.reply.as_deref().unwrap_or(&self.label)
    }
}

/// How a number is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// Thousands separators, at most two decimals.
    Number,
    /// A 0–1 ratio shown as a percentage.
    Percent,
    /// Exactly as the database returned it.
    Plain,
}

/// A JSON object read as `(key, value)` pairs in the order they were
/// written (`serde_json`'s `preserve_order` keeps it).
fn ordered<'de, D, T>(deserializer: D) -> Result<Vec<(String, T)>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let map = serde_json::Map::deserialize(deserializer)?;
    map.into_iter()
        .map(|(key, value)| {
            serde_json::from_value(value)
                .map(|value| (key.clone(), value))
                .map_err(|error| D::Error::custom(format!("`{key}`: {error}")))
        })
        .collect()
}
