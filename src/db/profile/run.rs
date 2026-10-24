//! Running a profile against the database.

use std::time::Duration;

use sqlx::Row;

use super::health::health_issues;
use super::heuristics::status_like;
use super::model::{Distribution, HealthIssue, HealthKind, Profile, RelationProfile};
use super::sql::{distribution_sql, health_sql, relation_sql, RelationCounts};
use super::MAX_TABLES;
use crate::db::driver::SqlDriver;
use crate::db::schema::{table_key, ColumnInfo, SchemaSnapshot, TableInfo};

/// A distribution query failed or timed out; the column is listed as
/// skipped.
#[derive(Debug)]
struct DistributionFailed;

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
    let all: Vec<_> = snapshot.tables().collect();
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
                    let Some(found) = RelationCounts::from_values(&values) else {
                        profile.skipped.push(format!("{key}.{}", fk.name));
                        continue;
                    };
                    let column = fk.columns.first().cloned();
                    if found.orphans > 0 {
                        profile.health.push(HealthIssue {
                            table: key.clone(),
                            column: column.clone(),
                            kind: HealthKind::Orphans {
                                count: found.orphans,
                            },
                        });
                    }
                    if let Some(count) = found.before_parent.filter(|&count| count > 0) {
                        profile.health.push(HealthIssue {
                            table: key.clone(),
                            column,
                            kind: HealthKind::BeforeParent { count },
                        });
                    }
                    profile.relations.push(RelationProfile {
                        table: key.clone(),
                        key_name: fk.name.clone(),
                        children: found.children,
                        parents: found.parents,
                        max_per_parent: found.max_per_parent,
                        orphans: found.orphans,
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
                Err(DistributionFailed) => profile.skipped.push(format!("{key}.{}", column.name)),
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
) -> Result<Option<Distribution>, DistributionFailed> {
    let (sql, sampled) = distribution_sql(schema, table, column);
    let rows = driver
        .query_read_only(&sql, timeout)
        .await
        .map_err(|_| DistributionFailed)?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    let (Ok(total), Ok(distinct)) = (first.try_get::<i64, _>(2), first.try_get::<i64, _>(3)) else {
        return Err(DistributionFailed);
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
