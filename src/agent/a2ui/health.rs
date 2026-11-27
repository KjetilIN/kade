//! A `health` component's report: the latest profile's data-quality
//! issues, each with a read-only query that shows the rows behind it, and
//! what the profile couldn't check — so a gap never reads as clean data.

use crate::db::profile::{HealthIssue, HealthKind, Profile};
use crate::db::schema::{resolve_tables, table_key, SchemaSnapshot};
use crate::sql::ident::{qualified_table_identifier, quote_identifier};

/// How many rows a fix query shows.
const FIX_LIMIT: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthRow {
    pub text: String,
    /// Broken data (orphans, repeats, rows older than their parent), not
    /// just odd data.
    pub serious: bool,
    /// A query listing the rows behind the issue, when one can be written.
    pub fix_sql: Option<String>,
}

/// What the latest profile says about a table, or all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthReport {
    /// Serious issues first.
    pub rows: Vec<HealthRow>,
    /// What the profile didn't check, or only checked on a sample.
    pub notes: Vec<String>,
    /// No issues, and everything in scope was checked: only then can the
    /// data be called clean.
    pub clean: bool,
}

/// How many failed checks a note names before it just counts the rest.
const NAMED_SKIPS: usize = 3;

/// The issues in `profile`, for `table` only when given, with how much of
/// that scope the profile actually checked.
pub fn health_report(
    profile: &Profile,
    table: Option<&str>,
    snapshot: &SchemaSnapshot,
) -> Result<HealthReport, String> {
    let wanted = match table {
        Some(name) => match resolve_tables(snapshot, name).as_slice() {
            [(schema, info)] => Some(table_key(schema, &info.name)),
            _ => return Err(format!("There's no table named {name}.")),
        },
        None => None,
    };
    let in_scope = |key: &str| wanted.as_ref().is_none_or(|wanted| key == wanted);

    let mut rows: Vec<HealthRow> = profile
        .health
        .iter()
        .filter(|issue| in_scope(&issue.table))
        .map(|issue| HealthRow {
            text: issue.describe(),
            serious: matches!(
                issue.kind,
                HealthKind::Orphans { .. }
                    | HealthKind::Duplicates { .. }
                    | HealthKind::BeforeParent { .. }
            ),
            fix_sql: fix_sql(issue, snapshot),
        })
        .collect();
    rows.sort_by_key(|row| !row.serious);

    let mut notes = Vec::new();
    // A table's own checks, its keys' and its columns' are skipped as
    // `key`, `key.<key name>` and `key.<column>`; the tables past the cap
    // as one line of their own.
    let skipped: Vec<&String> = profile
        .skipped
        .iter()
        .filter(|entry| {
            wanted
                .as_ref()
                .is_none_or(|key| *entry == key || entry.starts_with(&format!("{key}.")))
        })
        .collect();
    let checked = wanted.as_ref().map_or(!profile.tables.is_empty(), |key| {
        profile.tables.iter().any(|stats| stats.table == *key)
    });
    if let Some(key) = wanted.as_ref().filter(|_| !checked) {
        notes.push(format!(
            "{key} wasn't profiled, so its issues aren't known."
        ));
    }
    if !skipped.is_empty() {
        notes.push(skipped_note(&skipped));
    }
    let sampled = profile
        .tables
        .iter()
        .filter(|stats| stats.sampled && in_scope(&stats.table))
        .count();
    match (sampled, &wanted) {
        (0, _) => {}
        (_, Some(key)) => notes.push(format!("{key} was checked on a sample of its rows.")),
        (1, None) => notes.push("1 table was checked on a sample of its rows.".to_string()),
        (count, None) => notes.push(format!(
            "{count} tables were checked on a sample of their rows."
        )),
    }

    Ok(HealthReport {
        clean: rows.is_empty() && checked && skipped.is_empty(),
        rows,
        notes,
    })
}

fn skipped_note(skipped: &[&String]) -> String {
    let named = skipped
        .iter()
        .take(NAMED_SKIPS)
        .map(|entry| entry.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let rest = skipped.len().saturating_sub(NAMED_SKIPS);
    let checks = if skipped.len() == 1 {
        "check"
    } else {
        "checks"
    };
    if rest == 0 {
        format!("{} {checks} couldn't run: {named}.", skipped.len())
    } else {
        format!(
            "{} {checks} couldn't run: {named} and {rest} more.",
            skipped.len()
        )
    }
}

/// A query listing the rows behind `issue`.
fn fix_sql(issue: &HealthIssue, snapshot: &SchemaSnapshot) -> Option<String> {
    let (schema, name) = issue.table.split_once('.')?;
    let table = qualified_table_identifier(schema, name);
    let column = quote_identifier(issue.column.as_deref()?);
    let filter = match issue.kind {
        HealthKind::MostlyNull { .. } => format!("{column} IS NULL"),
        HealthKind::Negative { .. } => format!("{column} < 0"),
        HealthKind::Future { .. } => format!("{column} > now()"),
        HealthKind::Blank { .. } => format!("trim({column}::text) = ''"),
        HealthKind::Duplicates { .. } => {
            return Some(format!(
                "SELECT {column}, COUNT(*) AS copies FROM {table} GROUP BY {column} \
                 HAVING COUNT(*) > 1 ORDER BY copies DESC LIMIT {FIX_LIMIT}"
            ));
        }
        HealthKind::Orphans { .. } => return orphans_sql(issue, snapshot, &table, &column),
        HealthKind::BeforeParent { .. } => return None,
    };
    Some(format!(
        "SELECT * FROM {table} WHERE {filter} LIMIT {FIX_LIMIT}"
    ))
}

/// The child rows whose key points at a row that doesn't exist.
fn orphans_sql(
    issue: &HealthIssue,
    snapshot: &SchemaSnapshot,
    table: &str,
    column: &str,
) -> Option<String> {
    let info = snapshot.table(&issue.table)?;
    let child_column = issue.column.as_deref()?;
    let key = info
        .foreign_keys
        .iter()
        .find(|key| key.columns.len() == 1 && key.columns[0] == child_column)?;
    let parent = qualified_table_identifier(&key.ref_schema, &key.ref_table);
    let parent_column = quote_identifier(key.ref_columns.first()?);
    Some(format!(
        "SELECT c.* FROM {table} c LEFT JOIN {parent} p ON p.{parent_column} = c.{column} \
         WHERE c.{column} IS NOT NULL AND p.{parent_column} IS NULL LIMIT {FIX_LIMIT}"
    ))
}
