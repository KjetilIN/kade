use std::fmt::Write as _;
use std::time::Duration;

use sqlx::postgres::PgRow;

use crate::agent::tools::effect::ToolEffect;
use crate::agent::tools::output::ToolOutput;
use crate::agent::tools::tool_types::ToolType;
use crate::components::QueryOutput;
use crate::db::driver::SqlDriver;
use crate::db::schema::{SchemaSnapshot, TableInfo};
use crate::sql::statements::split_statements;

/// First words of statements that only read. `WITH` can still hide a
/// data-modifying CTE — that's caught by the read-only transaction, not here.
const READ_ONLY_LEADING_WORDS: &[&str] = &["SELECT", "VALUES", "WITH", "EXPLAIN", "SHOW", "TABLE"];

/// First words of statements that change rows but not the schema.
const MUTATING_LEADING_WORDS: &[&str] = &["INSERT", "UPDATE", "DELETE", "MERGE"];

/// Cells longer than this are cut in what the model sees.
const MAX_CELL_CHARS: usize = 200;

pub struct ToolExecutor {
    driver: SqlDriver,
    query_timeout: Duration,
    /// Rows beyond this are dropped from the result the model sees.
    max_rows: usize,
}

impl ToolExecutor {
    pub const fn new(driver: SqlDriver, query_timeout: Duration, max_rows: usize) -> Self {
        Self {
            driver,
            query_timeout,
            max_rows,
        }
    }

    pub const fn set_limits(&mut self, query_timeout: Duration, max_rows: usize) {
        self.query_timeout = query_timeout;
        self.max_rows = max_rows;
    }

    /// Parses `args` for `tool` and runs it.
    pub async fn execute(&mut self, tool: ToolType, args: &serde_json::Value) -> ToolOutput {
        match tool {
            ToolType::SelectQuery => match args.get("sql").and_then(serde_json::Value::as_str) {
                Some(sql) => self.select_query(sql).await,
                None => ToolOutput::error("This call is missing its `sql` argument."),
            },
            ToolType::ReadSchema => self.read_schema().await,
            ToolType::ReadTableColumns => {
                match args.get("table").and_then(serde_json::Value::as_str) {
                    Some(table) => self.read_table_columns(table).await,
                    None => ToolOutput::error("This call is missing its `table` argument."),
                }
            }
        }
    }

    async fn select_query(&mut self, sql: &str) -> ToolOutput {
        let statements = split_statements(sql);
        let [statement] = statements.as_slice() else {
            return ToolOutput::error(match statements.len() {
                0 => "This call didn't include a SQL statement.".to_string(),
                count => format!("This call included {count} SQL statements — send one at a time."),
            });
        };
        if classify_sql(statement) != ToolEffect::ReadOnly {
            return ToolOutput::error(
                "Only read-only statements are allowed here (SELECT, WITH, EXPLAIN, SHOW, TABLE, VALUES).",
            );
        }

        match self
            .driver
            .query_read_only(statement, self.query_timeout)
            .await
        {
            Ok(rows) => {
                let (text, truncated) = format_rows(&rows, self.max_rows);
                ToolOutput::ok(text, truncated)
            }
            Err(error) => ToolOutput::error(error.to_string()),
        }
    }

    /// Lists every table with its approximate row count.
    async fn read_schema(&mut self) -> ToolOutput {
        let snapshot = match self.driver.fetch_schema().await {
            Ok(snapshot) => snapshot,
            Err(error) => return ToolOutput::error(format!("Couldn't read the schema: {error}")),
        };
        let mut text = String::new();
        for (schema, table) in tables_of(&snapshot) {
            let rows = table
                .approx_row_count
                .map_or_else(String::new, |count| format!(" (~{count} rows)"));
            let _ = writeln!(text, "{schema}.{}{rows}", table.name);
        }
        if text.is_empty() {
            text.push_str("The connected role can't see any tables.");
        }
        ToolOutput::ok(text, false)
    }

    /// Describes the columns of the table named `wanted`.
    async fn read_table_columns(&mut self, wanted: &str) -> ToolOutput {
        let snapshot = match self.driver.fetch_schema().await {
            Ok(snapshot) => snapshot,
            Err(error) => return ToolOutput::error(format!("Couldn't read the schema: {error}")),
        };
        let matches: Vec<_> = tables_of(&snapshot)
            .filter(|(schema, table)| {
                table.name.eq_ignore_ascii_case(wanted)
                    || format!("{schema}.{}", table.name).eq_ignore_ascii_case(wanted)
            })
            .collect();
        if matches.is_empty() {
            return ToolOutput::error(format!(
                "There's no table named `{wanted}`. Run read_schema to see what's available."
            ));
        }
        let text = matches
            .into_iter()
            .map(|(schema, table)| describe_table(schema, table))
            .collect::<Vec<_>>()
            .join("\n");
        ToolOutput::ok(text, false)
    }
}

/// The highest effect among the statements in `sql`. Anything unrecognized
/// counts as destructive. This is a first filter, not the safety boundary:
/// when the lexer can't split `sql` it comes back as one statement, so only
/// its first word is seen — the read-only transaction is what guarantees
/// nothing is written.
pub fn classify_sql(sql: &str) -> ToolEffect {
    split_statements(sql)
        .iter()
        .map(|statement| classify_statement(statement))
        .max()
        .unwrap_or(ToolEffect::ReadOnly)
}

/// Looks only at the statement's first word. Kade's lexer doesn't cover all
/// of Postgres (e.g. `::` casts), so a full tokenize would wrongly reject
/// ordinary reads.
fn classify_statement(statement: &str) -> ToolEffect {
    let rest = skip_leading_comments(statement);
    if rest.is_empty() {
        return ToolEffect::ReadOnly;
    }
    let word_end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let word = &rest[..word_end];
    let is = |words: &[&str]| words.iter().any(|w| w.eq_ignore_ascii_case(word));

    if word.is_empty() {
        ToolEffect::Destructive
    } else if is(READ_ONLY_LEADING_WORDS) {
        ToolEffect::ReadOnly
    } else if is(MUTATING_LEADING_WORDS) {
        ToolEffect::Mutating
    } else {
        ToolEffect::Destructive
    }
}

fn skip_leading_comments(mut sql: &str) -> &str {
    loop {
        sql = sql.trim_start();
        if let Some(after) = sql.strip_prefix("--") {
            sql = after.split_once('\n').map_or("", |(_, rest)| rest);
        } else if let Some(after) = sql.strip_prefix("/*") {
            sql = after.split_once("*/").map_or("", |(_, rest)| rest);
        } else {
            return sql;
        }
    }
}

/// Formats up to `max_rows` rows as tab-separated text with a header line,
/// using the results table's cell formatting. The bool says whether rows
/// were dropped.
fn format_rows(rows: &[PgRow], max_rows: usize) -> (String, bool) {
    match QueryOutput::from_rows(&rows[..rows.len().min(max_rows)]) {
        QueryOutput::Table {
            columns,
            rows: cells,
        } => {
            let mut text = columns.join("\t");
            for row in &cells {
                text.push('\n');
                let line: Vec<_> = row
                    .iter()
                    .map(|cell| truncate_cell(cell.display()))
                    .collect();
                text.push_str(&line.join("\t"));
            }
            let truncated = rows.len() > max_rows;
            if truncated {
                let _ = write!(text, "\n(showing {max_rows} of {} rows)", rows.len());
            }
            (text, truncated)
        }
        QueryOutput::Message(message) => (message, false),
        QueryOutput::Error(_) => unreachable!("from_rows never produces an error"),
    }
}

fn truncate_cell(value: &str) -> String {
    let value = value.replace(['\t', '\n'], " ");
    match value.char_indices().nth(MAX_CELL_CHARS) {
        Some((cut, _)) => format!("{}...", &value[..cut]),
        None => value,
    }
}

/// Every table in the snapshot, paired with its schema's name.
fn tables_of(snapshot: &SchemaSnapshot) -> impl Iterator<Item = (&str, &TableInfo)> {
    snapshot.schemas.iter().flat_map(|schema| {
        schema
            .tables
            .iter()
            .map(move |table| (schema.name.as_str(), table))
    })
}

fn describe_table(schema: &str, table: &TableInfo) -> String {
    let mut text = format!("{schema}.{}", table.name);
    if let Some(count) = table.approx_row_count {
        let _ = write!(text, " (~{count} rows)");
    }
    for column in &table.columns {
        let key = if column.is_primary_key {
            " PRIMARY KEY"
        } else {
            ""
        };
        let _ = write!(text, "\n  {} {}{key}", column.name, column.data_type);
    }
    text
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::db::schema::ColumnInfo;

    /// Every call these tests make is rejected before the driver is used,
    /// so a driver that never connected is enough.
    fn executor() -> ToolExecutor {
        ToolExecutor::new(SqlDriver::disconnected(), Duration::from_secs(1), 50)
    }

    #[test]
    fn limits_can_be_changed_after_creation() {
        let mut executor = executor();
        executor.set_limits(Duration::from_secs(9), 7);
        assert_eq!(executor.query_timeout, Duration::from_secs(9));
        assert_eq!(executor.max_rows, 7);
    }

    #[tokio::test]
    async fn select_query_requires_the_sql_argument() {
        let output = executor()
            .execute(ToolType::SelectQuery, &json!({ "query": "SELECT 1" }))
            .await;
        assert!(output.is_error);
        assert!(output.content.contains("`sql`"));
    }

    #[tokio::test]
    async fn read_table_columns_requires_the_table_argument() {
        let output = executor()
            .execute(ToolType::ReadTableColumns, &json!({}))
            .await;
        assert!(output.is_error);
        assert!(output.content.contains("`table`"));
    }

    #[tokio::test]
    async fn select_query_rejects_more_than_one_statement() {
        let output = executor()
            .execute(
                ToolType::SelectQuery,
                &json!({ "sql": "SELECT 1; SELECT 2" }),
            )
            .await;
        assert!(output.is_error);
        assert!(output.content.contains("included 2 SQL statements"));
    }

    #[tokio::test]
    async fn select_query_rejects_an_empty_statement() {
        let output = executor()
            .execute(ToolType::SelectQuery, &json!({ "sql": "  -- nothing\n" }))
            .await;
        assert!(output.is_error);
        assert!(output.content.contains("didn't include a SQL statement"));
    }

    #[tokio::test]
    async fn select_query_rejects_writes_before_reaching_the_database() {
        for sql in ["DELETE FROM users", "DROP TABLE users", "TRUNCATE users"] {
            let output = executor()
                .execute(ToolType::SelectQuery, &json!({ "sql": sql }))
                .await;
            assert!(output.is_error, "{sql}");
            assert!(output.content.contains("read-only"), "{sql}");
        }
    }

    #[test]
    fn describe_table_lists_columns_types_and_primary_key() {
        let table = TableInfo {
            name: "users".to_string(),
            columns: vec![
                ColumnInfo {
                    name: "id".to_string(),
                    data_type: "integer".to_string(),
                    is_primary_key: true,
                },
                ColumnInfo {
                    name: "email".to_string(),
                    data_type: "text".to_string(),
                    is_primary_key: false,
                },
            ],
            approx_row_count: Some(42),
            foreign_keys: Vec::new(),
        };
        assert_eq!(
            describe_table("public", &table),
            "public.users (~42 rows)\n  id integer PRIMARY KEY\n  email text"
        );
    }

    #[test]
    fn describe_table_omits_an_unknown_row_count() {
        let table = TableInfo {
            name: "empty".to_string(),
            columns: Vec::new(),
            approx_row_count: None,
            foreign_keys: Vec::new(),
        };
        assert_eq!(describe_table("app", &table), "app.empty");
    }

    #[test]
    fn statements_without_any_code_classify_as_read_only() {
        assert_eq!(classify_sql(""), ToolEffect::ReadOnly);
        assert_eq!(classify_sql("-- just a comment"), ToolEffect::ReadOnly);
    }

    #[test]
    fn common_postgres_reads_classify_as_read_only() {
        for sql in [
            "SELECT id::text FROM users",
            "SELECT data->>'name' FROM events",
            "SELECT * FROM users WHERE email ILIKE '%@example.com'",
            "SELECT now() - interval '1 day'",
            "SELECT $$quoted$$",
            "SELECT ARRAY[1, 2]",
        ] {
            assert_eq!(classify_sql(sql), ToolEffect::ReadOnly, "{sql}");
        }
    }

    #[test]
    fn statements_not_starting_with_a_word_classify_as_destructive() {
        assert_eq!(classify_sql("(SELECT 1)"), ToolEffect::Destructive);
        assert_eq!(classify_sql("\\d users"), ToolEffect::Destructive);
    }

    #[test]
    fn leading_comments_are_skipped() {
        assert_eq!(
            classify_sql("/* note */ -- more\nDELETE FROM users"),
            ToolEffect::Mutating
        );
        assert_eq!(classify_sql("/* unterminated"), ToolEffect::ReadOnly);
    }

    #[test]
    fn reads_classify_as_read_only() {
        for sql in [
            "SELECT 1",
            "select * from users",
            "-- comment\nSELECT 1",
            "WITH t AS (SELECT 1) SELECT * FROM t",
            "EXPLAIN SELECT 1",
            "SHOW search_path",
        ] {
            assert_eq!(classify_sql(sql), ToolEffect::ReadOnly, "{sql}");
        }
    }

    #[test]
    fn writes_classify_as_mutating() {
        assert_eq!(classify_sql("DELETE FROM users"), ToolEffect::Mutating);
        assert_eq!(classify_sql("UPDATE users SET a = 1"), ToolEffect::Mutating);
    }

    #[test]
    fn unknown_statements_classify_as_destructive() {
        assert_eq!(classify_sql("DROP TABLE users"), ToolEffect::Destructive);
        assert_eq!(classify_sql("TRUNCATE users"), ToolEffect::Destructive);
    }

    #[test]
    fn the_most_dangerous_statement_wins() {
        assert_eq!(
            classify_sql("SELECT 1; DROP TABLE users"),
            ToolEffect::Destructive
        );
    }

    #[test]
    fn long_cells_are_cut_and_flattened() {
        assert_eq!(truncate_cell("a\tb\nc"), "a b c");
        let long = "x".repeat(MAX_CELL_CHARS + 5);
        assert_eq!(
            truncate_cell(&long),
            format!("{}...", "x".repeat(MAX_CELL_CHARS))
        );
    }
}
