//! Turning one table's probe values into health issues and stats.

use super::model::{ColumnRange, HealthIssue, HealthKind, TableStats};
use super::sql::Probe;
use crate::db::schema::TableInfo;

/// A column counts as mostly null at or above this share of nulls…
const MOSTLY_NULL_PERCENT: u8 = 90;
/// …once the table has at least this many rows.
const MIN_ROWS_FOR_HEALTH: i64 = 10;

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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::table;
    use crate::db::schema::ColumnInfo;

    fn column(name: &str, data_type: &str) -> ColumnInfo {
        ColumnInfo {
            name: name.into(),
            data_type: data_type.into(),
            is_primary_key: false,
        }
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
    fn short_values_keep_only_a_timestamps_date() {
        assert_eq!(
            short_value("2024-01-02 10:00:00+00", "timestamp with time zone"),
            "2024-01-02"
        );
        assert_eq!(short_value("2024-01", "timestamp"), "2024-01");
        assert_eq!(short_value("12.50", "numeric"), "12.50");
        assert_eq!(short_value("2024-01-02", "date"), "2024-01-02");
    }

    #[test]
    fn missing_or_unreadable_values_count_as_zero() {
        let users = table("users", &["id", "email"], &[]);
        let probes = [Probe::Rows, Probe::NonNull(1)];
        let (issues, stats) =
            health_issues("public.users", &users, &probes, &[Some("x".into())], false);
        assert!(issues.is_empty());
        assert_eq!(stats.rows, 0);
    }
}
