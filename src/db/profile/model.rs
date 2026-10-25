//! What a profile found, and the text summary the agent reads.

use std::fmt::Write as _;

use super::MAX_TABLES;
use crate::db::schema::{table_key, SchemaSnapshot};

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
        snapshot.tables().take(MAX_TABLES).any(|(schema, table)| {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::{snapshot, table};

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
        let snapshot = snapshot(vec![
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

    #[test]
    fn averages_handle_no_parents() {
        assert_eq!(rel(3, 0, 3).average(), "0");
        assert_eq!(rel(3, 2, 2).average(), "1.5");
    }

    #[test]
    fn a_distribution_with_every_value_listed_says_nothing_more() {
        let distribution = Distribution {
            table: "t".into(),
            column: "c".into(),
            total: 0,
            distinct: 1,
            values: vec![(Some("a".into()), 0)],
            sampled: false,
        };
        assert_eq!(distribution.describe(), "a <1%");
    }

    #[test]
    fn health_issues_read_as_one_line_each() {
        let issue = |column: Option<&str>, kind| HealthIssue {
            table: "public.t".into(),
            column: column.map(Into::into),
            kind,
        };
        assert_eq!(
            issue(Some("c"), HealthKind::Duplicates { extra: 2 }).describe(),
            "public.t.c has 2 repeated values though it looks unique"
        );
        assert_eq!(
            issue(None, HealthKind::Orphans { count: 1 }).describe(),
            "public.t has 1 values with no referenced row"
        );
        assert_eq!(
            issue(Some("d"), HealthKind::BeforeParent { count: 4 }).describe(),
            "public.t.d has 4 rows created before the row they reference"
        );
    }

    #[test]
    fn an_empty_profile_says_nothing_stood_out() {
        let summary = Profile::default().summary();
        assert!(summary.contains("Relations (referencing table.key: cardinality):\n- none\n"));
        assert!(summary.contains("- nothing stood out\n"));
        assert!(!summary.contains("Skipped"));
    }

    #[test]
    fn a_sampled_table_shows_its_estimate() {
        let profile = Profile {
            tables: vec![TableStats {
                table: "public.events".into(),
                rows: 1_000,
                estimated_rows: Some(5_000_000),
                sampled: true,
                ranges: Vec::new(),
            }],
            ..Profile::default()
        };
        assert!(profile
            .summary()
            .contains("- public.events: ~5000000 rows (checked on a sample of 1000)"));
    }
}
