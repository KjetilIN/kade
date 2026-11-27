//! A `health` component's rows: the latest profile's data-quality issues,
//! each with a read-only query that shows the rows behind it.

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

/// The issues in `profile`, for `table` only when given. Serious ones
/// first.
pub fn health_rows(
    profile: &Profile,
    table: Option<&str>,
    snapshot: &SchemaSnapshot,
) -> Result<Vec<HealthRow>, String> {
    let wanted = match table {
        Some(name) => match resolve_tables(snapshot, name).as_slice() {
            [(schema, info)] => Some(table_key(schema, &info.name)),
            _ => return Err(format!("There's no table named {name}.")),
        },
        None => None,
    };
    let mut rows: Vec<HealthRow> = profile
        .health
        .iter()
        .filter(|issue| wanted.as_ref().is_none_or(|key| issue.table == *key))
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
    Ok(rows)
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
