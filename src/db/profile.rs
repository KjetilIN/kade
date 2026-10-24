//! Cardinality and data-health profiling (#219): how the data behaves, as
//! opposed to how the schema is declared. Every query is read-only, runs
//! through `SqlDriver::query_read_only` under the query timeout, and samples
//! large tables.

use std::fmt::Write as _;
use std::time::Duration;

use sqlx::Row;

use crate::db::driver::SqlDriver;
use crate::db::schema::{ForeignKeyInfo, SchemaSnapshot, TableInfo};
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
const UNIQUE_LOOKING: [&str; 7] = [
    "email", "username", "slug", "code", "sku", "handle", "login",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Seconds since the epoch.
    pub computed_at: u64,
    pub relations: Vec<RelationProfile>,
    pub health: Vec<HealthIssue>,
    /// Tables or keys a query failed (or timed out) for.
    pub skipped: Vec<String>,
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
    /// One line explaining the issue, for a badge's hover text.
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
        }
    }
}

impl Profile {
    pub fn relation(&self, table: &str, key_name: &str) -> Option<&RelationProfile> {
        self.relations
            .iter()
            .find(|rel| rel.table == table && rel.key_name == key_name)
    }

    pub fn issues_for<'a>(&'a self, table: &'a str) -> impl Iterator<Item = &'a HealthIssue> {
        self.health.iter().filter(move |issue| issue.table == table)
    }

    /// A compact summary for the model.
    pub fn summary(&self) -> String {
        let mut text = String::from("Relations (referencing table.key: cardinality):\n");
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
        text.push_str("Data health:\n");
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

/// Children, distinct parents, max children per parent and orphans for one
/// key, in that column order.
pub fn relation_sql(schema: &str, table: &TableInfo, key: &ForeignKeyInfo) -> (String, bool) {
    let (from, sampled) = source(schema, table, "c");
    let columns: Vec<String> = key.columns.iter().map(|c| quote_identifier(c)).collect();
    let not_null = columns
        .iter()
        .map(|c| format!("c.{c} IS NOT NULL"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let picked = columns
        .iter()
        .enumerate()
        .map(|(i, c)| format!("c.{c} AS k{i}"))
        .collect::<Vec<_>>()
        .join(", ");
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
    let sql = format!(
        "WITH k AS (SELECT {picked} FROM {from} WHERE {not_null}), \
         g AS (SELECT count(*) AS n FROM k GROUP BY {keys}) \
         SELECT (SELECT count(*) FROM k)::bigint, \
         (SELECT count(*) FROM g)::bigint, \
         (SELECT coalesce(max(n), 0) FROM g)::bigint, \
         (SELECT count(*) FROM k WHERE NOT EXISTS (SELECT 1 FROM {parent} p WHERE {matches}))::bigint"
    );
    (sql, sampled)
}

/// Whether `column`'s name suggests its values should be unique.
fn looks_unique(column: &str) -> bool {
    let column = column.to_ascii_lowercase();
    UNIQUE_LOOKING
        .iter()
        .any(|word| column == *word || column.ends_with(&format!("_{word}")))
}

/// Row count, then non-null count per column, then distinct count per
/// unique-looking column (listed in the returned vector by index).
pub fn health_sql(schema: &str, table: &TableInfo) -> (String, Vec<usize>, bool) {
    let (from, sampled) = source(schema, table, "t");
    let mut parts = vec!["count(*)::bigint".to_string()];
    parts.extend(
        table
            .columns
            .iter()
            .map(|c| format!("count({})::bigint", quote_identifier(&c.name))),
    );
    let distinct: Vec<usize> = table
        .columns
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.is_primary_key && looks_unique(&c.name))
        .map(|(i, _)| i)
        .collect();
    parts.extend(distinct.iter().map(|&i| {
        format!(
            "count(DISTINCT {})::bigint",
            quote_identifier(&table.columns[i].name)
        )
    }));
    (
        format!("SELECT {} FROM {from}", parts.join(", ")),
        distinct,
        sampled,
    )
}

/// The health issues in one table's counts, as `health_sql` returns them.
pub fn health_issues(
    key: &str,
    table: &TableInfo,
    counts: &[i64],
    distinct: &[usize],
) -> Vec<HealthIssue> {
    let Some((&total, rest)) = counts.split_first() else {
        return Vec::new();
    };
    if total < MIN_ROWS_FOR_HEALTH {
        return Vec::new();
    }
    let (non_null, distinct_counts) = rest.split_at(table.columns.len().min(rest.len()));
    let mut issues = Vec::new();
    for (column, &filled) in table.columns.iter().zip(non_null) {
        let nulls = total - filled;
        let percent = u8::try_from(nulls * 100 / total).unwrap_or(100);
        if percent >= MOSTLY_NULL_PERCENT {
            issues.push(HealthIssue {
                table: key.to_string(),
                column: Some(column.name.clone()),
                kind: HealthKind::MostlyNull { percent },
            });
        }
    }
    for (&index, &unique) in distinct.iter().zip(distinct_counts) {
        let extra = non_null.get(index).copied().unwrap_or(0) - unique;
        if extra > 0 {
            issues.push(HealthIssue {
                table: key.to_string(),
                column: Some(table.columns[index].name.clone()),
                kind: HealthKind::Duplicates { extra },
            });
        }
    }
    issues
}

fn counts(row: &sqlx::postgres::PgRow) -> Vec<i64> {
    (0..row.len())
        .map(|i| row.try_get::<i64, _>(i).unwrap_or(0))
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
    for (schema, table) in all.into_iter().take(MAX_TABLES) {
        let key = table_key(schema, &table.name);
        for fk in &table.foreign_keys {
            let (sql, sampled) = relation_sql(schema, table, fk);
            match driver.query_read_only(&sql, timeout).await {
                Ok(rows) => {
                    let values = rows.first().map(counts).unwrap_or_default();
                    let [children, parents, max_per_parent, orphans] = values[..] else {
                        profile.skipped.push(format!("{key}.{}", fk.name));
                        continue;
                    };
                    if orphans > 0 {
                        profile.health.push(HealthIssue {
                            table: key.clone(),
                            column: fk.columns.first().cloned(),
                            kind: HealthKind::Orphans { count: orphans },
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
        let (sql, distinct, _) = health_sql(schema, table);
        match driver.query_read_only(&sql, timeout).await {
            Ok(rows) => {
                let values = rows.first().map(counts).unwrap_or_default();
                profile
                    .health
                    .extend(health_issues(&key, table, &values, &distinct));
            }
            Err(_) => profile.skipped.push(key),
        }
    }
    profile
}

#[cfg(test)]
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
        let (sql, sampled) = relation_sql("public", &child, &key);
        assert!(!sampled);
        assert!(sql.contains("FROM \"Line Items\" c WHERE c.a IS NOT NULL AND c.b IS NOT NULL"));
        assert!(sql.contains("GROUP BY k0, k1"));
        assert!(sql.contains("FROM sales.\"Orders\" p WHERE p.x = k.k0 AND p.\"Y\" = k.k1"));
    }

    #[test]
    fn large_tables_are_sampled() {
        let mut big = table("events", &["id", "user_id"], &[("user_id", "users")]);
        big.approx_row_count = Some(10_000_000);
        let (sql, sampled) = relation_sql("public", &big, &big.foreign_keys[0]);
        assert!(sampled);
        assert!(sql.contains("FROM events c TABLESAMPLE SYSTEM (1.00) WHERE"));
    }

    #[test]
    fn health_sql_counts_nulls_and_distinct_unique_looking_columns() {
        let mut users = table("users", &["id", "email", "bio"], &[]);
        users.columns.push(ColumnInfo {
            name: "Product Code".into(),
            data_type: "text".into(),
            is_primary_key: false,
        });
        let (sql, distinct, _) = health_sql("public", &users);
        assert_eq!(distinct, [1]);
        assert_eq!(
            sql,
            "SELECT count(*)::bigint, count(id)::bigint, count(email)::bigint, \
             count(bio)::bigint, count(\"Product Code\")::bigint, \
             count(DISTINCT email)::bigint FROM users t"
        );
    }

    #[test]
    fn health_issues_flag_mostly_null_and_duplicate_columns() {
        let users = table("users", &["id", "email", "bio"], &[]);
        // 100 rows; bio is 95% null; email has 3 repeats.
        let issues = health_issues("public.users", &users, &[100, 100, 100, 5, 97], &[1]);
        assert_eq!(
            issues,
            [
                HealthIssue {
                    table: "public.users".into(),
                    column: Some("bio".into()),
                    kind: HealthKind::MostlyNull { percent: 95 },
                },
                HealthIssue {
                    table: "public.users".into(),
                    column: Some("email".into()),
                    kind: HealthKind::Duplicates { extra: 3 },
                },
            ]
        );
        assert!(health_issues("public.users", &users, &[3, 3, 3, 0, 3], &[1]).is_empty());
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
        };
        let summary = profile.summary();
        assert!(summary.contains("public.orders.k: 1:N · avg 3.2"));
        assert!(summary.contains("public.users.bio is 95% null"));
        assert!(summary.contains("Skipped (failed or timed out): public.huge"));
        assert_eq!(profile.relation("public.orders", "k"), Some(&rel(16, 5, 7)));
        assert_eq!(profile.issues_for("public.users").count(), 1);
    }
}
