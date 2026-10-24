//! The read-only queries a profile runs: one per foreign key, one per
//! table for its health probes, and one per status-like column.

use std::fmt::Write as _;

use super::heuristics::{amount_like, is_temporal, is_text, looks_unique, past_only};
use crate::db::schema::{ColumnInfo, ForeignKeyInfo, TableInfo};
use crate::sql::ident::{qualified_table_identifier, quote_identifier};

/// Tables estimated above this many rows are read through `TABLESAMPLE`.
const SAMPLE_ABOVE_ROWS: i64 = 100_000;
/// Roughly how many rows a sampled table contributes.
const SAMPLE_TARGET_ROWS: f64 = 100_000.0;
/// The `TABLESAMPLE` percentage stays within this range.
const SAMPLE_PERCENT_RANGE: (f64, f64) = (0.01, 100.0);
/// How many of a column's most common values the summary lists.
const MAX_DISTRIBUTION_VALUES: usize = 6;

/// `FROM` target for `table` with the alias `alias`, sampled when it's
/// large (Postgres wants the alias before `TABLESAMPLE`). The bool says
/// whether it was sampled.
pub fn source(schema: &str, table: &TableInfo, alias: &str) -> (String, bool) {
    let name = qualified_table_identifier(schema, &table.name);
    match table.approx_row_count {
        Some(rows) if rows > SAMPLE_ABOVE_ROWS => {
            #[allow(clippy::cast_precision_loss)]
            let percent = (SAMPLE_TARGET_ROWS / rows as f64 * 100.0)
                .clamp(SAMPLE_PERCENT_RANGE.0, SAMPLE_PERCENT_RANGE.1);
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
pub fn created_column(table: &TableInfo) -> Option<&str> {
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

/// What [`relation_sql`]'s one row says about a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelationCounts {
    pub children: i64,
    pub parents: i64,
    pub max_per_parent: i64,
    pub orphans: i64,
    /// Children created before their parent; only counted when both
    /// tables have `created_at`.
    pub before_parent: Option<i64>,
}

impl RelationCounts {
    /// Reads the counts in [`relation_sql`]'s column order. `None` when a
    /// count is missing.
    pub const fn from_values(values: &[i64]) -> Option<Self> {
        let [children, parents, max_per_parent, orphans, ref rest @ ..] = *values else {
            return None;
        };
        Some(Self {
            children,
            parents,
            max_per_parent,
            orphans,
            before_parent: rest.first().copied(),
        })
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::table;

    fn column(name: &str, data_type: &str) -> ColumnInfo {
        ColumnInfo {
            name: name.into(),
            data_type: data_type.into(),
            is_primary_key: false,
        }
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
    fn distribution_sql_counts_the_top_values() {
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
    fn huge_tables_sample_at_least_the_minimum_percentage() {
        let mut huge = table("events", &["id"], &[]);
        huge.approx_row_count = Some(i64::MAX);
        let (from, sampled) = source("public", &huge, "t");
        assert!(sampled);
        assert_eq!(from, "events t TABLESAMPLE SYSTEM (0.01)");
    }

    #[test]
    fn tables_at_the_threshold_are_read_whole() {
        let mut edge = table("events", &["id"], &[]);
        edge.approx_row_count = Some(SAMPLE_ABOVE_ROWS);
        assert_eq!(
            source("public", &edge, "t"),
            ("events t".to_string(), false)
        );
        edge.approx_row_count = None;
        assert_eq!(
            source("public", &edge, "t"),
            ("events t".to_string(), false)
        );
    }

    #[test]
    fn relation_counts_are_read_in_column_order() {
        assert_eq!(
            RelationCounts::from_values(&[10, 4, 3, 1]),
            Some(RelationCounts {
                children: 10,
                parents: 4,
                max_per_parent: 3,
                orphans: 1,
                before_parent: None,
            })
        );
        assert_eq!(
            RelationCounts::from_values(&[10, 4, 3, 1, 2]).map(|c| c.before_parent),
            Some(Some(2))
        );
        assert_eq!(RelationCounts::from_values(&[1, 2, 3]), None);
    }

    #[test]
    fn created_at_only_counts_when_it_is_a_date() {
        let mut t = table("t", &["id"], &[]);
        t.columns.push(column("created_at", "text"));
        assert_eq!(created_column(&t), None);
        t.columns.push(column("Created_At", "date"));
        assert_eq!(created_column(&t), Some("Created_At"));
    }
}
