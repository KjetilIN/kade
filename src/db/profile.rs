//! Cardinality and data-health profiling (#219): how the data behaves, as
//! opposed to how the schema is declared. Every query is read-only, runs
//! through `SqlDriver::query_read_only` under the query timeout, and samples
//! large tables.

use std::fmt::Write as _;
use std::time::Duration;

use sqlx::Row;

use crate::db::driver::SqlDriver;
use crate::db::schema::{ColumnInfo, ForeignKeyInfo, SchemaSnapshot, TableInfo};
use crate::db::schema_graph::{table_key, tables_of};
use crate::sql::ident::{qualified_table_identifier, quote_identifier};

/// Tables estimated above this many rows are read through `TABLESAMPLE`.
const SAMPLE_ABOVE_ROWS: i64 = 100_000;
/// Roughly how many rows a sampled table contributes.
const SAMPLE_TARGET_ROWS: f64 = 100_000.0;
/// Schemas bigger than this are only partly profiled.
const MAX_TABLES: usize = 200;
/// A column counts as mostly null at or above this share of nulls…
const MOSTLY_NULL_PERCENT: u8 = 90;
/// …once the table has at least this many rows.
const MIN_ROWS_FOR_HEALTH: i64 = 10;
/// Column names that suggest values should be unique.
const UNIQUE_LOOKING: [&str; 6] = ["email", "username", "slug", "sku", "handle", "login"];
/// Words in a number column's name that say it shouldn't go negative.
const AMOUNT_WORDS: [&str; 8] = [
    "amount", "price", "total", "quantity", "qty", "cost", "fee", "subtotal",
];
/// Words in a date column's name that say it may lie ahead (a due date),
/// so values in the future aren't a problem.
const FUTURE_WORDS: [&str; 10] = [
    "expire",
    "expires",
    "expiry",
    "due",
    "scheduled",
    "expected",
    "estimated",
    "deadline",
    "until",
    "eta",
];
/// Text column names that hold a small set of values, like a status.
const CATEGORY_NAMES: [&str; 8] = [
    "status", "state", "type", "kind", "method", "carrier", "currency", "role",
];
/// How many of a column's most common values the summary lists.
const MAX_DISTRIBUTION_VALUES: usize = 6;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Seconds since the epoch.
    pub computed_at: u64,
    pub relations: Vec<RelationProfile>,
    pub health: Vec<HealthIssue>,
    /// Tables or keys a query failed (or timed out) for.
    pub skipped: Vec<String>,
    /// Row counts and the ranges of amount and date columns, per table.
    pub tables: Vec<TableStats>,
    /// The most common values of status-like columns.
    pub distributions: Vec<Distribution>,
}

/// One table's size, and the range of its amount and date columns.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TableStats {
    pub table: String,
    /// Rows read: the whole table, or the sample.
    pub rows: i64,
    /// Postgres's estimate of the whole table, when only a sample was read.
    #[serde(default)]
    pub estimated_rows: Option<i64>,
    pub sampled: bool,
    pub ranges: Vec<ColumnRange>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ColumnRange {
    pub column: String,
    pub min: String,
    pub max: String,
}

/// The most common values of one status-like column.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Distribution {
    pub table: String,
    pub column: String,
    /// Rows counted, nulls included.
    pub total: i64,
    /// How many different values there are, null counting as one.
    pub distinct: i64,
    /// The most common values, most common first; `None` is null.
    pub values: Vec<(Option<String>, i64)>,
    pub sampled: bool,
}

impl Distribution {
    /// `delivered 52%, shipped 21%, … (3 more values)`.
    #[allow(clippy::cast_precision_loss)]
    pub fn describe(&self) -> String {
        let total = self.total.max(1) as f64;
        let mut parts: Vec<String> = self
            .values
            .iter()
            .map(|(value, count)| {
                let percent = *count as f64 * 100.0 / total;
                let value = value.as_deref().unwrap_or("(null)");
                if percent < 1.0 {
                    format!("{value} <1%")
                } else {
                    format!("{value} {percent:.0}%")
                }
            })
            .collect();
        let rest = self.distinct - i64::try_from(self.values.len()).unwrap_or(0);
        if rest > 0 {
            let noun = if rest == 1 { "value" } else { "values" };
            parts.push(format!("… ({rest} more {noun})"));
        }
        parts.join(", ")
    }
}

/// What one foreign key looks like in the data.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RelationProfile {
    /// The referencing table, `schema.table`.
    pub table: String,
    pub key_name: String,
    /// Referencing rows with the key set.
    pub children: i64,
    /// Distinct referenced rows those children point at.
    pub parents: i64,
    pub max_per_parent: i64,
    /// Children whose referenced row doesn't exist.
    pub orphans: i64,
    pub sampled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HealthKind {
    MostlyNull {
        percent: u8,
    },
    /// Rows beyond the first for each repeated value.
    Duplicates {
        extra: i64,
    },
    Orphans {
        count: i64,
    },
    /// An amount-like number below zero.
    Negative {
        count: i64,
    },
    /// A date that should be in the past lies in the future.
    Future {
        count: i64,
    },
    /// Empty or whitespace-only text.
    Blank {
        count: i64,
    },
    /// Rows created before the row their key points at.
    BeforeParent {
        count: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HealthIssue {
    pub table: String,
    pub column: Option<String>,
    pub kind: HealthKind,
}

impl RelationProfile {
    /// `1:1`, or `1:N · avg 3.2` with the mean children per parent.
    pub fn label(&self) -> String {
        if self.children == 0 {
            "no rows".to_string()
        } else if self.max_per_parent <= 1 {
            "1:1".to_string()
        } else {
            format!("1:N · avg {}", self.average())
        }
    }

    /// Mean children per referenced row, to one decimal.
    #[allow(clippy::cast_precision_loss)]
    pub fn average(&self) -> String {
        if self.parents == 0 {
            return "0".to_string();
        }
        format!("{:.1}", self.children as f64 / self.parents as f64)
    }
}

impl HealthIssue {
    /// One line explaining the issue, for the agent.
    pub fn describe(&self) -> String {
        let at = self.column.as_ref().map_or_else(
            || self.table.clone(),
            |column| format!("{}.{column}", self.table),
        );
        match self.kind {
            HealthKind::MostlyNull { percent } => format!("{at} is {percent}% null"),
            HealthKind::Duplicates { extra } => {
                format!("{at} has {extra} repeated values though it looks unique")
            }
            HealthKind::Orphans { count } => {
                format!("{at} has {count} values with no referenced row")
            }
            HealthKind::Negative { count } => format!("{at} has {count} negative values"),
            HealthKind::Future { count } => format!("{at} has {count} dates in the future"),
            HealthKind::Blank { count } => format!("{at} has {count} empty or blank values"),
            HealthKind::BeforeParent { count } => {
                format!("{at} has {count} rows created before the row they reference")
            }
        }
    }
}

/// A profile older than this is re-run when the overlay is shown.
pub const MAX_AGE_SECS: u64 = 24 * 60 * 60;

impl Profile {
    /// Whether this profile should be run again before it's shown: it's
    /// older than `MAX_AGE_SECS`, or `snapshot` has a foreign key it never
    /// looked at (the schema changed since). Keys that failed count as
    /// looked at, and only the tables `run` profiles are checked, so a
    /// fresh profile is never stale.
    pub fn is_stale(&self, snapshot: &SchemaSnapshot, now: u64) -> bool {
        if now.saturating_sub(self.computed_at) > MAX_AGE_SECS {
            return true;
        }
        tables_of(snapshot).take(MAX_TABLES).any(|(schema, table)| {
            let key = table_key(schema, &table.name);
            table.foreign_keys.iter().any(|fk| {
                self.relation(&key, &fk.name).is_none()
                    && !self.skipped.contains(&format!("{key}.{}", fk.name))
            })
        })
    }

    pub fn relation(&self, table: &str, key_name: &str) -> Option<&RelationProfile> {
        self.relations
            .iter()
            .find(|rel| rel.table == table && rel.key_name == key_name)
    }

    /// A compact summary for the model.
    pub fn summary(&self) -> String {
        let mut text = String::new();
        if !self.tables.is_empty() {
            text.push_str("Tables (rows; range of amount and date columns):\n");
            for stats in &self.tables {
                match stats.estimated_rows.filter(|_| stats.sampled) {
                    Some(estimate) => {
                        let _ = write!(
                            text,
                            "- {}: ~{estimate} rows (checked on a sample of {})",
                            stats.table, stats.rows
                        );
                    }
                    None => {
                        let _ = write!(text, "- {}: {} rows", stats.table, stats.rows);
                    }
                }
                for range in &stats.ranges {
                    let _ = write!(text, " · {} {} to {}", range.column, range.min, range.max);
                }
                text.push('\n');
            }
        }
        if !self.distributions.is_empty() {
            text.push_str("Values of status-like columns:\n");
            for distribution in &self.distributions {
                let sampled = if distribution.sampled {
                    " (sampled)"
                } else {
                    ""
                };
                let _ = writeln!(
                    text,
                    "- {}.{}: {}{sampled}",
                    distribution.table,
                    distribution.column,
                    distribution.describe()
                );
            }
        }
        text.push_str("Relations (referencing table.key: cardinality):\n");
        for rel in &self.relations {
            let sampled = if rel.sampled { " (sampled)" } else { "" };
            let _ = writeln!(
                text,
                "- {}.{}: {} — {} rows, {} referenced, max {} per parent{sampled}",
                rel.table,
                rel.key_name,
                rel.label(),
                rel.children,
                rel.parents,
                rel.max_per_parent
            );
        }
        if self.relations.is_empty() {
            text.push_str("- none\n");
        }
        text.push_str(
            "Data health (nulls, repeats in unique-looking columns, orphans, negative \
             amounts, future dates, blank text, rows older than what they reference):\n",
        );
        for issue in &self.health {
            let _ = writeln!(text, "- {}", issue.describe());
        }
        if self.health.is_empty() {
            text.push_str("- nothing stood out\n");
        }
        if !self.skipped.is_empty() {
            let _ = writeln!(
                text,
                "Skipped (failed or timed out): {}",
                self.skipped.join(", ")
            );
        }
        text.push_str(
            "This covers every table, column and foreign key; answer from it, and only \
             query further to look into one specific finding.",
        );
        text
    }
}

/// `FROM` target for `table` with the alias `alias`, sampled when it's
/// large (Postgres wants the alias before `TABLESAMPLE`). The bool says
/// whether it was sampled.
fn source(schema: &str, table: &TableInfo, alias: &str) -> (String, bool) {
    let name = qualified_table_identifier(schema, &table.name);
    match table.approx_row_count {
        Some(rows) if rows > SAMPLE_ABOVE_ROWS => {
            #[allow(clippy::cast_precision_loss)]
            let percent = (SAMPLE_TARGET_ROWS / rows as f64 * 100.0).clamp(0.01, 100.0);
            (
                format!("{name} {alias} TABLESAMPLE SYSTEM ({percent:.2})"),
                true,
            )
        }
        _ => (format!("{name} {alias}"), false),
    }
}

/// The `created_at`-style column of `table`, when it has one: compared
/// across a key to find rows created before the row they point at.
fn created_column(table: &TableInfo) -> Option<&str> {
    table
        .columns
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case("created_at") && is_temporal(&c.data_type))
        .map(|c| c.name.as_str())
}

/// Children, distinct parents, max children per parent and orphans for one
/// key, in that column order, then (when both tables have `created_at`)
/// children created before their parent.
pub fn relation_sql(
    schema: &str,
    table: &TableInfo,
    key: &ForeignKeyInfo,
    parent_table: Option<&TableInfo>,
) -> (String, bool) {
    let (from, sampled) = source(schema, table, "c");
    let columns: Vec<String> = key.columns.iter().map(|c| quote_identifier(c)).collect();
    let not_null = columns
        .iter()
        .map(|c| format!("c.{c} IS NOT NULL"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let created = created_column(table).zip(parent_table.and_then(created_column));
    let mut picked = columns
        .iter()
        .enumerate()
        .map(|(i, c)| format!("c.{c} AS k{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    if let Some((child_created, _)) = created {
        let _ = write!(picked, ", c.{} AS created", quote_identifier(child_created));
    }
    let keys = (0..columns.len())
        .map(|i| format!("k{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let matches = key
        .ref_columns
        .iter()
        .enumerate()
        .map(|(i, c)| format!("p.{} = k.k{i}", quote_identifier(c)))
        .collect::<Vec<_>>()
        .join(" AND ");
    let parent = qualified_table_identifier(&key.ref_schema, &key.ref_table);
    let mut sql = format!(
        "WITH k AS (SELECT {picked} FROM {from} WHERE {not_null}), \
         g AS (SELECT count(*) AS n FROM k GROUP BY {keys}) \
         SELECT (SELECT count(*) FROM k)::bigint, \
         (SELECT count(*) FROM g)::bigint, \
         (SELECT coalesce(max(n), 0) FROM g)::bigint, \
         (SELECT count(*) FROM k WHERE NOT EXISTS (SELECT 1 FROM {parent} p WHERE {matches}))::bigint"
    );
    if let Some((_, parent_created)) = created {
        let _ = write!(
            sql,
            ", (SELECT count(*) FROM k JOIN {parent} p ON {matches} WHERE k.created < p.{})::bigint",
            quote_identifier(parent_created)
        );
    }
    (sql, sampled)
}

/// Whether `column`'s name suggests its values should be unique.
/// `code` only on its own: `zip_code`, `country_code` and the like repeat
/// by nature.
fn looks_unique(column: &str) -> bool {
    let column = column.to_ascii_lowercase();
    column == "code"
        || UNIQUE_LOOKING
            .iter()
            .any(|word| column == *word || column.ends_with(&format!("_{word}")))
}

fn name_words(column: &str) -> Vec<String> {
    column
        .to_ascii_lowercase()
        .split(['_', ' '])
        .map(str::to_string)
        .collect()
}

fn is_numeric(data_type: &str) -> bool {
    matches!(
        data_type,
        "smallint" | "integer" | "bigint" | "numeric" | "real" | "double precision" | "money"
    )
}

fn is_temporal(data_type: &str) -> bool {
    data_type.starts_with("timestamp") || data_type == "date"
}

fn is_text(data_type: &str) -> bool {
    matches!(
        data_type,
        "text" | "character varying" | "character" | "citext"
    )
}

/// A number column whose name says it's an amount, price or quantity.
fn amount_like(table: &TableInfo, column: &ColumnInfo) -> bool {
    is_numeric(&column.data_type)
        && !column.is_primary_key
        && !table.is_foreign_key_column(&column.name)
        && name_words(&column.name)
            .iter()
            .any(|word| AMOUNT_WORDS.contains(&word.as_str()))
}

/// A date column whose values should all be in the past.
fn past_only(column: &ColumnInfo) -> bool {
    is_temporal(&column.data_type)
        && !name_words(&column.name)
            .iter()
            .any(|word| FUTURE_WORDS.contains(&word.as_str()))
}

/// A column holding a small set of values, like a status or an enum.
pub fn status_like(column: &ColumnInfo) -> bool {
    if column.is_primary_key {
        return false;
    }
    let name = column.name.to_ascii_lowercase();
    column.data_type == "USER-DEFINED"
        || (is_text(&column.data_type)
            && (CATEGORY_NAMES.contains(&name.as_str())
                || ["_status", "_type", "_kind", "_method"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))))
}

/// One value the per-table query reads. The column index is into
/// `TableInfo::columns`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    Rows,
    NonNull(usize),
    Distinct(usize),
    Negative(usize),
    Future(usize),
    Blank(usize),
    Min(usize),
    Max(usize),
}

/// One query per table reading every `Probe`, each as text, in order.
pub fn health_sql(schema: &str, table: &TableInfo) -> (String, Vec<Probe>, bool) {
    let (from, sampled) = source(schema, table, "t");
    let mut probes = vec![Probe::Rows];
    probes.extend((0..table.columns.len()).map(Probe::NonNull));
    for (i, column) in table.columns.iter().enumerate() {
        if !column.is_primary_key && looks_unique(&column.name) {
            probes.push(Probe::Distinct(i));
        }
        if amount_like(table, column) {
            probes.extend([Probe::Negative(i), Probe::Min(i), Probe::Max(i)]);
        }
        if past_only(column) {
            probes.extend([Probe::Future(i), Probe::Min(i), Probe::Max(i)]);
        }
        if is_text(&column.data_type) && !column.is_primary_key {
            probes.push(Probe::Blank(i));
        }
    }
    let quoted = |i: usize| quote_identifier(&table.columns[i].name);
    let parts: Vec<String> = probes
        .iter()
        .map(|probe| match *probe {
            Probe::Rows => "count(*)::text".to_string(),
            Probe::NonNull(i) => format!("count({})::text", quoted(i)),
            Probe::Distinct(i) => format!("count(DISTINCT {})::text", quoted(i)),
            Probe::Negative(i) => format!("count(*) FILTER (WHERE {} < 0)::text", quoted(i)),
            Probe::Future(i) => format!("count(*) FILTER (WHERE {} > now())::text", quoted(i)),
            Probe::Blank(i) => format!("count(*) FILTER (WHERE btrim({}) = '')::text", quoted(i)),
            Probe::Min(i) => format!("min({})::text", quoted(i)),
            Probe::Max(i) => format!("max({})::text", quoted(i)),
        })
        .collect();
    (
        format!("SELECT {} FROM {from}", parts.join(", ")),
        probes,
        sampled,
    )
}

/// A date or timestamp as its date only; other values as they are.
fn short_value(value: &str, data_type: &str) -> String {
    if data_type.starts_with("timestamp") {
        value.get(..10).unwrap_or(value).to_string()
    } else {
        value.to_string()
    }
}

/// The issues and stats in one table's probe values, as `health_sql`
/// returns them.
pub fn health_issues(
    key: &str,
    table: &TableInfo,
    probes: &[Probe],
    values: &[Option<String>],
    sampled: bool,
) -> (Vec<HealthIssue>, TableStats) {
    let count = |index: usize| -> i64 {
        values
            .get(index)
            .and_then(Option::as_deref)
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    let find = |wanted: Probe| probes.iter().position(|p| *p == wanted);
    let total = find(Probe::Rows).map_or(0, count);
    let mut stats = TableStats {
        table: key.to_string(),
        rows: total,
        estimated_rows: table.approx_row_count,
        sampled,
        ranges: Vec::new(),
    };
    let mut issues = Vec::new();
    let mut flag = |column: usize, kind: HealthKind| {
        issues.push(HealthIssue {
            table: key.to_string(),
            column: Some(table.columns[column].name.clone()),
            kind,
        });
    };
    for (index, probe) in probes.iter().enumerate() {
        match *probe {
            Probe::Min(i) => {
                let max = find(Probe::Max(i)).and_then(|at| values.get(at).cloned().flatten());
                if let (Some(min), Some(max)) = (values.get(index).cloned().flatten(), max) {
                    let data_type = &table.columns[i].data_type;
                    stats.ranges.push(ColumnRange {
                        column: table.columns[i].name.clone(),
                        min: short_value(&min, data_type),
                        max: short_value(&max, data_type),
                    });
                }
            }
            _ if total < MIN_ROWS_FOR_HEALTH => {}
            Probe::NonNull(i) => {
                let nulls = total - count(index);
                let percent = u8::try_from(nulls * 100 / total).unwrap_or(100);
                if percent >= MOSTLY_NULL_PERCENT {
                    flag(i, HealthKind::MostlyNull { percent });
                }
            }
            Probe::Distinct(i) => {
                let filled = find(Probe::NonNull(i)).map_or(0, count);
                let extra = filled - count(index);
                if extra > 0 {
                    flag(i, HealthKind::Duplicates { extra });
                }
            }
            Probe::Negative(i) if count(index) > 0 => {
                flag(
                    i,
                    HealthKind::Negative {
                        count: count(index),
                    },
                );
            }
            Probe::Future(i) if count(index) > 0 => {
                flag(
                    i,
                    HealthKind::Future {
                        count: count(index),
                    },
                );
            }
            Probe::Blank(i) if count(index) > 0 => {
                flag(
                    i,
                    HealthKind::Blank {
                        count: count(index),
                    },
                );
            }
            _ => {}
        }
    }
    (issues, stats)
}

/// The most common values of a status-like column, with the total and the
/// number of different values.
pub fn distribution_sql(schema: &str, table: &TableInfo, column: &ColumnInfo) -> (String, bool) {
    let (from, sampled) = source(schema, table, "t");
    (
        format!(
            "SELECT v, n, sum(n) OVER ()::bigint, count(*) OVER ()::bigint \
             FROM (SELECT {}::text AS v, count(*)::bigint AS n FROM {from} GROUP BY 1) g \
             ORDER BY n DESC, v LIMIT {MAX_DISTRIBUTION_VALUES}",
            quote_identifier(&column.name)
        ),
        sampled,
    )
}

fn counts(row: &sqlx::postgres::PgRow) -> Vec<i64> {
    (0..row.len())
        .map(|i| row.try_get::<i64, _>(i).unwrap_or(0))
        .collect()
}

fn texts(row: &sqlx::postgres::PgRow) -> Vec<Option<String>> {
    (0..row.len())
        .map(|i| row.try_get::<Option<String>, _>(i).unwrap_or(None))
        .collect()
}

/// Profiles every key and table in `snapshot`. A query that fails or times
/// out is listed in `skipped` instead of failing the whole profile.
pub async fn run(
    driver: &mut SqlDriver,
    snapshot: &SchemaSnapshot,
    timeout: Duration,
    now: u64,
) -> Profile {
    let mut profile = Profile {
        computed_at: now,
        ..Profile::default()
    };
    let all: Vec<_> = tables_of(snapshot).collect();
    if all.len() > MAX_TABLES {
        profile.skipped.push(format!(
            "{} tables beyond the first {MAX_TABLES}",
            all.len() - MAX_TABLES
        ));
    }
    for (schema, table) in all.iter().copied().take(MAX_TABLES) {
        let key = table_key(schema, &table.name);
        for fk in &table.foreign_keys {
            let parent = all
                .iter()
                .find(|(s, t)| *s == fk.ref_schema && t.name == fk.ref_table)
                .map(|(_, t)| *t);
            let (sql, sampled) = relation_sql(schema, table, fk, parent);
            match driver.query_read_only(&sql, timeout).await {
                Ok(rows) => {
                    let values = rows.first().map(counts).unwrap_or_default();
                    let [children, parents, max_per_parent, orphans, ..] = values[..] else {
                        profile.skipped.push(format!("{key}.{}", fk.name));
                        continue;
                    };
                    let column = fk.columns.first().cloned();
                    if orphans > 0 {
                        profile.health.push(HealthIssue {
                            table: key.clone(),
                            column: column.clone(),
                            kind: HealthKind::Orphans { count: orphans },
                        });
                    }
                    if let Some(&count) = values.get(4).filter(|&&count| count > 0) {
                        profile.health.push(HealthIssue {
                            table: key.clone(),
                            column,
                            kind: HealthKind::BeforeParent { count },
                        });
                    }
                    profile.relations.push(RelationProfile {
                        table: key.clone(),
                        key_name: fk.name.clone(),
                        children,
                        parents,
                        max_per_parent,
                        orphans,
                        sampled,
                    });
                }
                Err(_) => profile.skipped.push(format!("{key}.{}", fk.name)),
            }
        }
        if table.columns.is_empty() {
            continue;
        }
        let (sql, probes, sampled) = health_sql(schema, table);
        match driver.query_read_only(&sql, timeout).await {
            Ok(rows) => {
                let values = rows.first().map(texts).unwrap_or_default();
                let (issues, stats) = health_issues(&key, table, &probes, &values, sampled);
                profile.health.extend(issues);
                profile.tables.push(stats);
            }
            Err(_) => profile.skipped.push(key.clone()),
        }
        for column in table.columns.iter().filter(|c| status_like(c)) {
            match distribution(driver, schema, table, column, timeout).await {
                Ok(Some(found)) => profile.distributions.push(found),
                Ok(None) => {}
                Err(()) => profile.skipped.push(format!("{key}.{}", column.name)),
            }
        }
    }
    profile
}

/// Runs `distribution_sql` for one column; `None` when the table is empty.
async fn distribution(
    driver: &mut SqlDriver,
    schema: &str,
    table: &TableInfo,
    column: &ColumnInfo,
    timeout: Duration,
) -> Result<Option<Distribution>, ()> {
    let (sql, sampled) = distribution_sql(schema, table, column);
    let rows = driver
        .query_read_only(&sql, timeout)
        .await
        .map_err(|_| ())?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    let (Ok(total), Ok(distinct)) = (first.try_get::<i64, _>(2), first.try_get::<i64, _>(3)) else {
        return Err(());
    };
    Ok(Some(Distribution {
        table: table_key(schema, &table.name),
        column: column.name.clone(),
        total,
        distinct,
        values: rows
            .iter()
            .map(|row| {
                (
                    row.try_get::<Option<String>, _>(0).unwrap_or(None),
                    row.try_get::<i64, _>(1).unwrap_or(0),
                )
            })
            .collect(),
        sampled,
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::schema::ColumnInfo;
    use crate::db::schema_graph::test_support::table;

    fn rel(children: i64, parents: i64, max: i64) -> RelationProfile {
        RelationProfile {
            table: "public.orders".into(),
            key_name: "k".into(),
            children,
            parents,
            max_per_parent: max,
            orphans: 0,
            sampled: false,
        }
    }

    #[test]
    fn stale_when_old_or_missing_a_key() {
        let snapshot = crate::db::schema_graph::test_support::snapshot(vec![
            table("customers", &["id"], &[]),
            table(
                "orders",
                &["id", "customer_id"],
                &[("customer_id", "customers")],
            ),
            table("payments", &["id", "order_id"], &[("order_id", "orders")]),
        ]);
        let mut profile = Profile {
            computed_at: 1_000,
            relations: vec![RelationProfile {
                table: "public.orders".into(),
                key_name: "orders_customer_id_fkey".into(),
                ..rel(1, 1, 1)
            }],
            skipped: vec!["public.payments.payments_order_id_fkey".into()],
            ..Profile::default()
        };
        assert!(!profile.is_stale(&snapshot, 1_000 + MAX_AGE_SECS));
        assert!(profile.is_stale(&snapshot, 1_001 + MAX_AGE_SECS));
        profile.skipped.clear();
        assert!(
            profile.is_stale(&snapshot, 1_000),
            "payments' key was never profiled"
        );
    }

    #[test]
    fn labels_tell_one_to_one_from_one_to_many() {
        assert_eq!(rel(5, 5, 1).label(), "1:1");
        assert_eq!(rel(16, 5, 7).label(), "1:N · avg 3.2");
        assert_eq!(rel(0, 0, 0).label(), "no rows");
    }

    #[test]
    fn relation_sql_quotes_names_and_pairs_composite_columns() {
        let child = table("Line Items", &["id", "a", "b"], &[]);
        let key = ForeignKeyInfo {
            name: "fk".into(),
            columns: vec!["a".into(), "b".into()],
            ref_schema: "sales".into(),
            ref_table: "Orders".into(),
            ref_columns: vec!["x".into(), "Y".into()],
        };
        let (sql, sampled) = relation_sql("public", &child, &key, None);
        assert!(!sampled);
        assert!(!sql.contains("created"), "{sql}");
        assert!(sql.contains("FROM \"Line Items\" c WHERE c.a IS NOT NULL AND c.b IS NOT NULL"));
        assert!(sql.contains("GROUP BY k0, k1"));
        assert!(sql.contains("FROM sales.\"Orders\" p WHERE p.x = k.k0 AND p.\"Y\" = k.k1"));
    }

    #[test]
    fn large_tables_are_sampled() {
        let mut big = table("events", &["id", "user_id"], &[("user_id", "users")]);
        big.approx_row_count = Some(10_000_000);
        let (sql, sampled) = relation_sql("public", &big, &big.foreign_keys[0], None);
        assert!(sampled);
        assert!(sql.contains("FROM events c TABLESAMPLE SYSTEM (1.00) WHERE"));
    }

    #[test]
    fn only_identifier_like_names_look_unique() {
        for name in ["email", "Work_Email", "slug", "product_sku", "code"] {
            assert!(looks_unique(name), "{name}");
        }
        for name in [
            "zip_code",
            "country_code",
            "postal_code",
            "bio",
            "emails_sent",
        ] {
            assert!(!looks_unique(name), "{name}");
        }
    }

    fn column(name: &str, data_type: &str) -> ColumnInfo {
        ColumnInfo {
            name: name.into(),
            data_type: data_type.into(),
            is_primary_key: false,
        }
    }

    #[test]
    fn relation_sql_compares_created_at_when_both_tables_have_it() {
        let mut orders = table("orders", &["id"], &[]);
        orders
            .columns
            .push(column("created_at", "timestamp with time zone"));
        let mut payments = table("payments", &["id", "order_id"], &[("order_id", "orders")]);
        payments
            .columns
            .push(column("created_at", "timestamp with time zone"));
        let (sql, _) = relation_sql(
            "public",
            &payments,
            &payments.foreign_keys[0],
            Some(&orders),
        );
        assert!(
            sql.contains("c.order_id AS k0, c.created_at AS created"),
            "{sql}"
        );
        assert!(
            sql.ends_with(
                "(SELECT count(*) FROM k JOIN orders p ON p.id = k.k0 WHERE k.created < p.created_at)::bigint"
            ),
            "{sql}"
        );
    }

    #[test]
    fn columns_are_classified_by_type_and_name() {
        let orders = table(
            "orders",
            &["id", "customer_id"],
            &[("customer_id", "customers")],
        );
        assert!(amount_like(&orders, &column("total_amount", "numeric")));
        assert!(amount_like(&orders, &column("quantity", "integer")));
        assert!(!amount_like(&orders, &column("rating", "smallint")));
        assert!(!amount_like(&orders, &column("total_label", "text")));
        assert!(!amount_like(&orders, &orders.columns[1]));
        assert!(past_only(&column("created_at", "timestamp with time zone")));
        assert!(past_only(&column("birth_date", "date")));
        assert!(!past_only(&column(
            "expires_at",
            "timestamp without time zone"
        )));
        assert!(!past_only(&column("due_date", "date")));
        assert!(status_like(&column("status", "USER-DEFINED")));
        assert!(status_like(&column("method", "text")));
        assert!(status_like(&column("payment_type", "character varying")));
        assert!(!status_like(&column("description", "text")));
        assert!(!status_like(&column("state_id", "bigint")));
    }

    #[test]
    fn health_sql_reads_every_probe_as_text() {
        let mut orders = table("orders", &["id", "email"], &[]);
        orders.columns.push(column("total", "numeric"));
        orders
            .columns
            .push(column("created_at", "timestamp with time zone"));
        orders.columns.push(column("Note", "text"));
        let (sql, probes, _) = health_sql("public", &orders);
        assert_eq!(
            probes,
            [
                Probe::Rows,
                Probe::NonNull(0),
                Probe::NonNull(1),
                Probe::NonNull(2),
                Probe::NonNull(3),
                Probe::NonNull(4),
                Probe::Distinct(1),
                Probe::Negative(2),
                Probe::Min(2),
                Probe::Max(2),
                Probe::Future(3),
                Probe::Min(3),
                Probe::Max(3),
                Probe::Blank(4),
            ]
        );
        assert!(
            sql.starts_with("SELECT count(*)::text, count(id)::text,"),
            "{sql}"
        );
        assert!(sql.contains(
            "count(*) FILTER (WHERE total < 0)::text, min(total)::text, max(total)::text"
        ));
        assert!(sql.contains("count(*) FILTER (WHERE created_at > now())::text"));
        assert!(
            sql.ends_with("count(*) FILTER (WHERE btrim(\"Note\") = '')::text FROM orders t"),
            "{sql}"
        );
    }

    #[test]
    fn health_issues_flag_each_kind_and_collect_ranges() {
        let mut users = table("users", &["id", "email", "bio"], &[]);
        users.columns[2].data_type = "text".into();
        users.columns.push(column("balance_amount", "numeric"));
        users
            .columns
            .push(column("created_at", "timestamp with time zone"));
        let probes = [
            Probe::Rows,
            Probe::NonNull(1),
            Probe::NonNull(2),
            Probe::Distinct(1),
            Probe::Blank(2),
            Probe::Negative(3),
            Probe::Min(3),
            Probe::Max(3),
            Probe::Future(4),
            Probe::Min(4),
            Probe::Max(4),
        ];
        let value = |v: &str| Some(v.to_string());
        // 100 rows; bio 95% null and 2 blank; email 3 repeats; 4 negative
        // balances; 1 future date.
        let values = [
            value("100"),
            value("100"),
            value("5"),
            value("97"),
            value("2"),
            value("4"),
            value("-10.00"),
            value("250.00"),
            value("1"),
            value("2024-01-02 10:00:00+00"),
            value("2031-05-06 00:00:00+00"),
        ];
        let (issues, stats) = health_issues("public.users", &users, &probes, &values, true);
        let kinds: Vec<_> = issues
            .iter()
            .map(|i| (i.column.as_deref().unwrap(), i.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("bio", HealthKind::MostlyNull { percent: 95 }),
                ("email", HealthKind::Duplicates { extra: 3 }),
                ("bio", HealthKind::Blank { count: 2 }),
                ("balance_amount", HealthKind::Negative { count: 4 }),
                ("created_at", HealthKind::Future { count: 1 }),
            ]
        );
        assert_eq!(stats.rows, 100);
        assert!(stats.sampled);
        assert_eq!(
            stats.ranges,
            [
                ColumnRange {
                    column: "balance_amount".into(),
                    min: "-10.00".into(),
                    max: "250.00".into()
                },
                ColumnRange {
                    column: "created_at".into(),
                    min: "2024-01-02".into(),
                    max: "2031-05-06".into()
                },
            ]
        );

        // Too few rows to judge: no issues, but still the stats.
        let few = [value("3"), value("3"), value("0"), value("3")];
        let (issues, stats) = health_issues("public.users", &users, &probes[..4], &few, false);
        assert!(issues.is_empty());
        assert_eq!(stats.rows, 3);
    }

    #[test]
    fn distributions_describe_their_top_values() {
        let distribution = Distribution {
            table: "public.orders".into(),
            column: "status".into(),
            total: 200,
            distinct: 4,
            values: vec![
                (Some("delivered".into()), 150),
                (Some("shipped".into()), 48),
                (None, 1),
            ],
            sampled: false,
        };
        assert_eq!(
            distribution.describe(),
            "delivered 75%, shipped 24%, (null) <1%, … (1 more value)"
        );
        let (sql, _) = distribution_sql(
            "public",
            &table("orders", &["id"], &[]),
            &column("status", "USER-DEFINED"),
        );
        assert!(
            sql.contains(
                "SELECT status::text AS v, count(*)::bigint AS n FROM orders t GROUP BY 1"
            ),
            "{sql}"
        );
        assert!(sql.ends_with("ORDER BY n DESC, v LIMIT 6"), "{sql}");
    }

    #[test]
    fn the_summary_lists_relations_issues_and_skips() {
        let profile = Profile {
            computed_at: 1,
            relations: vec![rel(16, 5, 7)],
            health: vec![HealthIssue {
                table: "public.users".into(),
                column: Some("bio".into()),
                kind: HealthKind::MostlyNull { percent: 95 },
            }],
            skipped: vec!["public.huge".into()],
            tables: vec![TableStats {
                table: "public.orders".into(),
                rows: 16,
                estimated_rows: None,
                sampled: false,
                ranges: vec![ColumnRange {
                    column: "total".into(),
                    min: "1".into(),
                    max: "9".into(),
                }],
            }],
            distributions: Vec::new(),
        };
        let summary = profile.summary();
        assert!(
            summary.contains("- public.orders: 16 rows · total 1 to 9"),
            "{summary}"
        );
        assert!(summary.contains("public.orders.k: 1:N · avg 3.2"));
        assert!(summary.contains("public.users.bio is 95% null"));
        assert!(summary.contains("Skipped (failed or timed out): public.huge"));
        assert_eq!(profile.relation("public.orders", "k"), Some(&rel(16, 5, 7)));
    }
}
