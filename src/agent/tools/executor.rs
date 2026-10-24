use std::fmt::Write as _;
use std::time::Duration;

use sqlx::postgres::PgRow;

use serde_json::Value;

use crate::agent::tools::output::{ToolOutput, UiAction};
use crate::agent::tools::tool_types::ToolType;
use crate::agent::touched::touched_by;
use crate::components::QueryOutput;
use crate::db::driver::SqlDriver;
use crate::db::profile;
use crate::db::schema::{SchemaSnapshot, TableInfo};
use crate::db::schema_graph::{
    column_list, describe_hop, incoming, join_paths, relations, resolve_table_key, resolve_tables,
    subset, table_key, tables_of, to_join_path, Relation,
};
use crate::sql::classify::{classify_sql, StatementKind};
use crate::sql::statements::split_statements;
use crate::state::diagram::{DomainGroup, OTHER_GROUP};
use crate::state::notes::{agent_context, Note, NoteAuthor};
use crate::state::now_secs;

/// Cells longer than this are cut in what the model sees.
const MAX_CELL_CHARS: usize = 200;

/// `show_in_diagram` refuses views bigger than this; a picture of more
/// tables stops answering anything.
const MAX_VIEW_TABLES: usize = 30;

pub struct ToolExecutor {
    driver: SqlDriver,
    query_timeout: Duration,
    /// Rows beyond this are dropped from the result the model sees.
    max_rows: usize,
    /// The project's saved notes, added to results about the tables they're
    /// on (#218).
    notes: Vec<Note>,
    /// The diagram's named groups of tables (#217), for `read_groups`.
    groups: Vec<DomainGroup>,
    /// The last schema a tool fetched, reused to match a query's tables
    /// against notes without another round trip.
    schema: Option<SchemaSnapshot>,
}

impl ToolExecutor {
    pub const fn new(driver: SqlDriver, query_timeout: Duration, max_rows: usize) -> Self {
        Self {
            driver,
            query_timeout,
            max_rows,
            notes: Vec::new(),
            groups: Vec::new(),
            schema: None,
        }
    }

    /// The notes handed to the agent alongside results, refreshed before
    /// each turn.
    pub fn set_notes(&mut self, notes: Vec<Note>) {
        self.notes = notes;
    }

    /// The diagram's groups, refreshed before each turn.
    pub fn set_groups(&mut self, groups: Vec<DomainGroup>) {
        self.groups = groups;
    }

    pub const fn set_limits(&mut self, query_timeout: Duration, max_rows: usize) {
        self.query_timeout = query_timeout;
        self.max_rows = max_rows;
    }

    /// Parses `args` for `tool` and runs it.
    pub async fn execute(&mut self, tool: ToolType, args: &Value) -> ToolOutput {
        let text = |field: &str| args.get(field).and_then(Value::as_str);
        let missing = |field: &str| {
            ToolOutput::error(format!("This call is missing its `{field}` argument."))
        };
        match tool {
            ToolType::SelectQuery => match text("sql") {
                Some(sql) => self.select_query(sql).await,
                None => missing("sql"),
            },
            ToolType::ReadSchema => {
                let with_relations = args
                    .get("relations")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.with_schema(|snapshot| {
                    ToolOutput::ok(schema_listing(snapshot, with_relations), false)
                })
                .await
            }
            ToolType::ReadTableColumns => match text("table") {
                Some(table) => {
                    let notes = self.notes.clone();
                    self.with_schema(|snapshot| table_columns(snapshot, table, &notes))
                        .await
                }
                None => missing("table"),
            },
            ToolType::ExecuteStatement => match text("sql") {
                Some(sql) => self.execute_statement(sql).await,
                None => missing("sql"),
            },
            ToolType::FindJoinPath => match (text("from"), text("to")) {
                (Some(from), Some(to)) => {
                    let notes = self.notes.clone();
                    self.with_schema(|snapshot| find_join_path(snapshot, from, to, &notes))
                        .await
                }
                (None, _) => missing("from"),
                (_, None) => missing("to"),
            },
            ToolType::ShowInDiagram => match args.get("tables").and_then(Value::as_array) {
                Some(tables) => {
                    let caption = text("caption").unwrap_or_default();
                    self.with_schema(|snapshot| show_in_diagram(snapshot, tables, caption))
                        .await
                }
                None => missing("tables"),
            },
            ToolType::GroupDomains => match args.get("groups").and_then(Value::as_array) {
                Some(groups) => {
                    self.with_schema(|snapshot| group_domains(snapshot, groups))
                        .await
                }
                None => missing("groups"),
            },
            ToolType::ProposeNote => match (text("table"), text("text")) {
                (Some(table), Some(note)) => {
                    self.with_schema(|snapshot| propose_note(snapshot, table, text("column"), note))
                        .await
                }
                (None, _) => missing("table"),
                (_, None) => missing("text"),
            },
            ToolType::ProfileSchema => self.profile_schema().await,
            ToolType::ReadGroups => {
                let groups = self.groups.clone();
                self.with_schema(|snapshot| read_groups(snapshot, &groups, text("group")))
                    .await
            }
            ToolType::ReadNotes => {
                let notes = self.notes.clone();
                self.with_schema(|snapshot| read_notes(snapshot, &notes, text("table")))
                    .await
            }
        }
    }

    /// Fetches the schema fresh (the agent should see tables created a
    /// moment ago) and remembers it for note matching.
    async fn fetch_schema(&mut self) -> Result<SchemaSnapshot, ToolOutput> {
        match self.driver.fetch_schema().await {
            Ok(snapshot) => {
                self.schema = Some(snapshot.clone());
                Ok(snapshot)
            }
            Err(error) => Err(ToolOutput::error(format!(
                "Couldn't read the schema: {error}"
            ))),
        }
    }

    async fn with_schema(&mut self, run: impl FnOnce(&SchemaSnapshot) -> ToolOutput) -> ToolOutput {
        match self.fetch_schema().await {
            Ok(snapshot) => run(&snapshot),
            Err(output) => output,
        }
    }

    /// Notes on the tables `sql` reads, when there are any notes at all.
    async fn notes_for_sql(&mut self, sql: &str) -> String {
        if self.notes.is_empty() {
            return String::new();
        }
        let snapshot = match self.schema.clone() {
            Some(snapshot) => snapshot,
            None => match self.fetch_schema().await {
                Ok(snapshot) => snapshot,
                Err(_) => return String::new(),
            },
        };
        let touched = touched_by(
            ToolType::SelectQuery.name(),
            &serde_json::json!({ "sql": sql }),
            &snapshot,
        );
        agent_context(&self.notes, &touched.tables)
    }

    async fn profile_schema(&mut self) -> ToolOutput {
        let snapshot = match self.fetch_schema().await {
            Ok(snapshot) => snapshot,
            Err(output) => return output,
        };
        let profile =
            profile::run(&mut self.driver, &snapshot, self.query_timeout, now_secs()).await;
        ToolOutput::ok(profile.summary(), false).with_ui(UiAction::Profile(Box::new(profile)))
    }

    /// Runs one statement as-is through the same path as the query editor.
    /// Only reached after the user approved this exact call.
    async fn execute_statement(&mut self, sql: &str) -> ToolOutput {
        let statements = split_statements(sql);
        let [statement] = statements.as_slice() else {
            return ToolOutput::error(match statements.len() {
                0 => "This call didn't include a SQL statement.".to_string(),
                count => format!("This call included {count} SQL statements — send one at a time."),
            });
        };

        match self.driver.query(statement, self.query_timeout).await {
            Ok(rows) if rows.is_empty() => {
                ToolOutput::ok("The statement ran and returned no rows.".to_string(), false)
            }
            Ok(rows) => {
                let (text, truncated) = format_rows(&rows, self.max_rows);
                ToolOutput::ok(text, truncated)
            }
            Err(error) => ToolOutput::error(error.to_string()),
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
        if classify_sql(statement) != StatementKind::ReadOnly {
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
                let (mut text, truncated) = format_rows(&rows, self.max_rows);
                text.push_str(&self.notes_for_sql(statement).await);
                ToolOutput::ok(text, truncated)
            }
            Err(error) => ToolOutput::error(error.to_string()),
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

/// `read_schema`: every table with its approximate row count, and with
/// `with_relations` the tables it references.
fn schema_listing(snapshot: &SchemaSnapshot, with_relations: bool) -> String {
    let mut text = String::new();
    for (schema, table) in tables_of(snapshot) {
        let rows = table
            .approx_row_count
            .map_or_else(String::new, |count| format!(" (~{count} rows)"));
        let _ = write!(text, "{schema}.{}{rows}", table.name);
        if with_relations {
            let mut targets: Vec<String> = table
                .foreign_keys
                .iter()
                .map(|key| short_key(schema, &table_key(&key.ref_schema, &key.ref_table)))
                .collect();
            targets.dedup();
            if !targets.is_empty() {
                let _ = write!(text, " → {}", targets.join(", "));
            }
        }
        text.push('\n');
    }
    if text.is_empty() {
        text.push_str("The connected role can't see any tables.");
    }
    text
}

/// `key` without its schema when that's the same as `schema`, to keep
/// listings of large schemas short.
fn short_key(schema: &str, key: &str) -> String {
    key.strip_prefix(&format!("{schema}."))
        .unwrap_or(key)
        .to_string()
}

/// `read_table_columns`: every table named `wanted`, described.
fn table_columns(snapshot: &SchemaSnapshot, wanted: &str, notes: &[Note]) -> ToolOutput {
    let matches = resolve_tables(snapshot, wanted);
    if matches.is_empty() {
        return ToolOutput::error(format!(
            "There's no table named `{wanted}`. Run read_schema to see what's available."
        ));
    }
    let relations = relations(snapshot);
    let keys: Vec<String> = matches
        .iter()
        .map(|(schema, table)| table_key(schema, &table.name))
        .collect();
    let mut text = matches
        .into_iter()
        .map(|(schema, table)| {
            let key = table_key(schema, &table.name);
            describe_table(schema, table, &incoming(&relations, &key))
        })
        .collect::<Vec<_>>()
        .join("\n");
    text.push_str(&agent_context(notes, &keys));
    ToolOutput::ok(text, false)
}

/// Columns, primary key, the keys this table declares and the keys that
/// point at it. Composite keys stay one line each.
fn describe_table(schema: &str, table: &TableInfo, referenced_by: &[&Relation<'_>]) -> String {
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
    if !table.foreign_keys.is_empty() {
        text.push_str("\n  references:");
        for key in &table.foreign_keys {
            let _ = write!(
                text,
                "\n    {} → {}.{}{}",
                column_list(&key.columns),
                key.ref_schema,
                key.ref_table,
                column_list(&key.ref_columns)
            );
        }
    }
    if !referenced_by.is_empty() {
        text.push_str("\n  referenced by:");
        for rel in referenced_by {
            let _ = write!(
                text,
                "\n    {}{} → {}",
                rel.from,
                column_list(&rel.key.columns),
                column_list(&rel.key.ref_columns)
            );
        }
    }
    text
}

/// `find_join_path`: the shortest paths and the first one's SQL.
fn find_join_path(snapshot: &SchemaSnapshot, from: &str, to: &str, notes: &[Note]) -> ToolOutput {
    let (from_key, to_key) = match (
        resolve_table_key(snapshot, from),
        resolve_table_key(snapshot, to),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(error), _) | (_, Err(error)) => return ToolOutput::error(error),
    };
    if from_key == to_key {
        return ToolOutput::error("`from` and `to` are the same table; there's nothing to join.");
    }
    let paths = join_paths(snapshot, &from_key, &to_key);
    let Some(best) = paths.first() else {
        return ToolOutput::ok(
            format!("No foreign-key path connects {from_key} and {to_key}; join on columns you've checked by hand, if at all."),
            false,
        );
    };
    let mut text = format!("Shortest path ({} hops):\n", best.len());
    for hop in best {
        let _ = writeln!(text, "  {}", describe_hop(hop));
    }
    let path = to_join_path(best);
    let _ = write!(text, "SQL:\n{}", path.sql);
    for (index, alternative) in paths.iter().enumerate().skip(1) {
        let _ = write!(text, "\nAlternative {index}:");
        for hop in alternative {
            let _ = write!(text, "\n  {}", describe_hop(hop));
        }
    }
    text.push_str(&agent_context(notes, &path.tables));
    ToolOutput::ok(text, false).with_ui(UiAction::ShowJoinPath(path))
}

/// Resolves every name in `names`, or explains which ones don't resolve.
fn resolve_all<'a>(
    snapshot: &SchemaSnapshot,
    names: impl Iterator<Item = &'a Value>,
) -> Result<Vec<String>, String> {
    let mut keys = Vec::new();
    let mut problems = Vec::new();
    for name in names {
        match name.as_str().map(|name| resolve_table_key(snapshot, name)) {
            Some(Ok(key)) if !keys.contains(&key) => keys.push(key),
            Some(Ok(_)) => {}
            Some(Err(error)) => problems.push(error),
            None => problems.push("Table names must be strings.".to_string()),
        }
    }
    if problems.is_empty() {
        Ok(keys)
    } else {
        Err(problems.join("\n"))
    }
}

/// `show_in_diagram`: checks the tables and asks the app to show them.
fn show_in_diagram(snapshot: &SchemaSnapshot, tables: &[Value], caption: &str) -> ToolOutput {
    let keys = match resolve_all(snapshot, tables.iter()) {
        Ok(keys) => keys,
        Err(error) => return ToolOutput::error(error),
    };
    if keys.is_empty() {
        return ToolOutput::error("Name at least one table to show.");
    }
    if keys.len() > MAX_VIEW_TABLES {
        return ToolOutput::error(format!(
            "That's {} tables; show at most {MAX_VIEW_TABLES} so the picture stays readable.",
            keys.len()
        ));
    }
    let caption = caption.trim().to_string();
    let wanted: std::collections::HashSet<String> = keys.iter().cloned().collect();
    ToolOutput::ok(
        format!(
            "A diagram of {} is now shown in the chat, under this step.",
            keys.join(", ")
        ),
        false,
    )
    .with_ui(UiAction::ShowTables {
        tables: subset(snapshot, &wanted),
        caption,
    })
}

/// `group_domains`: checks the grouping and asks the app to draw it.
fn group_domains(snapshot: &SchemaSnapshot, groups: &[Value]) -> ToolOutput {
    let mut result: Vec<DomainGroup> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut problems = Vec::new();
    for group in groups {
        let name = group
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if name.is_empty() {
            problems.push("Every group needs a name.".to_string());
            continue;
        }
        if name.eq_ignore_ascii_case(OTHER_GROUP)
            || result.iter().any(|g| g.name.eq_ignore_ascii_case(name))
        {
            problems.push(format!(
                "The group name `{name}` is used twice or reserved."
            ));
            continue;
        }
        let tables = group
            .get("tables")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        match resolve_all(snapshot, tables.iter()) {
            Ok(keys) => {
                for key in &keys {
                    if seen.contains(key) {
                        problems.push(format!("{key} is in more than one group."));
                    }
                }
                seen.extend(keys.iter().cloned());
                if !keys.is_empty() {
                    result.push(DomainGroup {
                        name: name.to_string(),
                        tables: keys,
                    });
                }
            }
            Err(error) => problems.push(error),
        }
    }
    if !problems.is_empty() {
        return ToolOutput::error(problems.join("\n"));
    }
    if result.is_empty() {
        return ToolOutput::error("Name at least one group with at least one table.");
    }
    let others = tables_of(snapshot)
        .map(|(schema, table)| table_key(schema, &table.name))
        .filter(|key| !seen.contains(key))
        .count();
    let mut text = format!("The diagram now shows {} groups", result.len());
    if others > 0 {
        let _ = write!(text, ", plus {others} tables in \"{OTHER_GROUP}\"");
    }
    text.push('.');
    ToolOutput::ok(text, false).with_ui(UiAction::SetGroups(result))
}

/// `propose_note`, once the user approved it: checks the target and asks the
/// app to save the note.
fn propose_note(
    snapshot: &SchemaSnapshot,
    table: &str,
    column: Option<&str>,
    text: &str,
) -> ToolOutput {
    let key = match resolve_table_key(snapshot, table) {
        Ok(key) => key,
        Err(error) => return ToolOutput::error(error),
    };
    let text = text.trim();
    if text.is_empty() {
        return ToolOutput::error("The note is empty.");
    }
    let target = match column.map(str::trim).filter(|c| !c.is_empty()) {
        None => key,
        Some(column) => {
            let info = tables_of(snapshot)
                .find(|(schema, t)| table_key(schema, &t.name) == key)
                .map(|(_, t)| t);
            match info.and_then(|t| {
                t.columns
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(column))
            }) {
                Some(found) => format!("{key}.{}", found.name),
                None => return ToolOutput::error(format!("{key} has no column named `{column}`.")),
            }
        }
    };
    ToolOutput::ok(format!("Saved the note on {target}."), false).with_ui(UiAction::SaveNote(
        Note {
            target,
            text: text.to_string(),
            author: NoteAuthor::Agent,
            // Stamped when the user saves it.
            created_at: 0,
        },
    ))
}

/// The diagram's groups with their tables, or the one named `wanted`.
/// Tables dropped since they were grouped are left out.
fn read_groups(
    snapshot: &SchemaSnapshot,
    groups: &[DomainGroup],
    wanted: Option<&str>,
) -> ToolOutput {
    let present: Vec<String> = tables_of(snapshot)
        .map(|(schema, table)| table_key(schema, &table.name))
        .collect();
    let line = |group: &DomainGroup| {
        let tables: Vec<&str> = group
            .tables
            .iter()
            .filter(|key| present.contains(key))
            .map(String::as_str)
            .collect();
        if tables.is_empty() {
            format!("{}: (no tables)", group.name)
        } else {
            format!("{}: {}", group.name, tables.join(", "))
        }
    };
    if groups.is_empty() {
        return ToolOutput::ok("No groups have been made on the diagram yet.", false);
    }
    if let Some(wanted) = wanted.map(str::trim).filter(|w| !w.is_empty()) {
        return groups
            .iter()
            .find(|g| g.name.eq_ignore_ascii_case(wanted))
            .map_or_else(
                || {
                    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
                    ToolOutput::error(format!(
                        "There's no group named `{wanted}`. The groups are: {}.",
                        names.join(", ")
                    ))
                },
                |group| ToolOutput::ok(line(group), false),
            );
    }
    let mut lines: Vec<String> = groups.iter().map(line).collect();
    let ungrouped: Vec<&str> = present
        .iter()
        .filter(|key| !groups.iter().any(|g| g.tables.contains(key)))
        .map(String::as_str)
        .collect();
    if !ungrouped.is_empty() {
        lines.push(format!("Not in a group: {}", ungrouped.join(", ")));
    }
    ToolOutput::ok(lines.join("\n"), false)
}

/// Every note longer than this in total is left out of a full listing.
const MAX_NOTES_LISTING_CHARS: usize = 4000;

/// The notes on one table (`wanted`), or all of them, grouped by table.
fn read_notes(snapshot: &SchemaSnapshot, notes: &[Note], wanted: Option<&str>) -> ToolOutput {
    let only = match wanted.map(str::trim).filter(|w| !w.is_empty()) {
        Some(wanted) => match resolve_table_key(snapshot, wanted) {
            Ok(key) => Some(key),
            Err(error) => return ToolOutput::error(error),
        },
        None => None,
    };
    let mut tables: Vec<&str> = Vec::new();
    for note in notes {
        if only.as_deref().is_none_or(|key| key == note.table()) && !tables.contains(&note.table())
        {
            tables.push(note.table());
        }
    }
    if tables.is_empty() {
        let text = only.map_or_else(
            || "No notes saved yet.".to_string(),
            |key| format!("No notes on {key}."),
        );
        return ToolOutput::ok(text, false);
    }
    let mut text = String::new();
    let mut left_out = 0;
    for table in tables {
        let mut block = format!("{table}:\n");
        let mut count = 0;
        for note in notes.iter().filter(|note| note.table() == table) {
            let author = match note.author {
                NoteAuthor::User => "user",
                NoteAuthor::Agent => "agent",
            };
            let _ = writeln!(block, "- {} ({author}): {}", note.target, note.text);
            count += 1;
        }
        if text.len() + block.len() > MAX_NOTES_LISTING_CHARS && !text.is_empty() {
            left_out += count;
        } else {
            text.push_str(&block);
        }
    }
    if left_out > 0 {
        let noun = if left_out == 1 { "note" } else { "notes" };
        let _ = write!(
            text,
            "({left_out} more {noun} left out; pass `table` to narrow)"
        );
    }
    ToolOutput::ok(text.trim_end().to_string(), false)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::db::schema::{ColumnInfo, ForeignKeyInfo, SchemaInfo};
    use crate::db::schema_graph::test_support::{shop, snapshot, table};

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
            describe_table("public", &table, &[]),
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
        assert_eq!(describe_table("app", &table, &[]), "app.empty");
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

    fn note(target: &str, text: &str) -> Note {
        Note {
            target: target.to_string(),
            text: text.to_string(),
            author: NoteAuthor::User,
            created_at: 0,
        }
    }

    #[test]
    fn table_columns_list_outgoing_and_incoming_keys() {
        let output = table_columns(&shop(), "orders", &[]);
        assert!(!output.is_error);
        assert!(output.content.contains(
            "  references:\n    (customer_id) → public.customers(id)\n    (billing_address_id) → public.addresses(id)"
        ));
        assert!(output
            .content
            .contains("  referenced by:\n    public.order_items(order_id) → (id)"));
        assert!(table_columns(&shop(), "nope", &[]).is_error);
    }

    #[test]
    fn composite_and_cross_schema_keys_are_one_line_each() {
        let mut line = table("line", &["id", "a", "b"], &[]);
        line.foreign_keys.push(ForeignKeyInfo {
            name: "line_parent_fkey".to_string(),
            columns: vec!["a".to_string(), "b".to_string()],
            ref_schema: "sales".to_string(),
            ref_table: "parent".to_string(),
            ref_columns: vec!["x".to_string(), "y".to_string()],
        });
        let mut snap = snapshot(vec![line]);
        snap.schemas.push(SchemaInfo {
            name: "sales".to_string(),
            tables: vec![table("parent", &["x", "y"], &[])],
        });
        let child = table_columns(&snap, "line", &[]).content;
        assert!(child.ends_with("  references:\n    (a, b) → sales.parent(x, y)"));
        let parent = table_columns(&snap, "sales.parent", &[]).content;
        assert!(parent.ends_with("  referenced by:\n    public.line(a, b) → (x, y)"));
    }

    #[test]
    fn keys_to_hidden_tables_are_still_listed() {
        let snap = snapshot(vec![table(
            "orders",
            &["id", "user_id"],
            &[("user_id", "secret_users")],
        )]);
        let output = table_columns(&snap, "orders", &[]).content;
        assert!(output.contains("(user_id) → public.secret_users(id)"));
    }

    #[test]
    fn read_schema_marks_relations_compactly_when_asked() {
        let plain = schema_listing(&shop(), false);
        assert!(plain.contains("public.orders (~10 rows)\n"));
        assert!(!plain.contains('→'));
        let related = schema_listing(&shop(), true);
        assert!(related.contains("public.orders (~10 rows) → customers, addresses\n"));
        assert!(related.contains("public.customers (~10 rows)\n"));
    }

    #[test]
    fn table_columns_include_notes_on_that_table_only() {
        let notes = [
            note("public.orders.total", "in cents"),
            note("public.tags", "unused"),
        ];
        let output = table_columns(&shop(), "orders", &notes).content;
        assert!(output.contains("public.orders.total: in cents"));
        assert!(!output.contains("unused"));
    }

    #[test]
    fn find_join_path_returns_the_path_sql_and_alternatives() {
        let output = find_join_path(&shop(), "order_items", "customers", &[]);
        assert!(output.content.starts_with("Shortest path (2 hops):"));
        assert!(output
            .content
            .contains("JOIN customers t2 ON t2.id = t1.customer_id"));
        let Some(UiAction::ShowJoinPath(path)) = output.ui else {
            panic!("expected a join path action");
        };
        assert_eq!(
            path.tables,
            ["public.order_items", "public.orders", "public.customers"]
        );

        let tie = find_join_path(&shop(), "orders", "addresses", &[]);
        assert!(tie.content.contains("Alternative 1:"));
    }

    #[test]
    fn find_join_path_explains_missing_and_identical_tables() {
        assert!(find_join_path(&shop(), "orders", "nope", &[]).is_error);
        assert!(find_join_path(&shop(), "orders", "public.orders", &[]).is_error);
        let none = find_join_path(&shop(), "orders", "tags", &[]);
        assert!(!none.is_error);
        assert!(none.content.starts_with("No foreign-key path"));
        assert_eq!(none.ui, None);
    }

    #[test]
    fn show_in_diagram_validates_and_dedupes_tables() {
        let output = show_in_diagram(
            &shop(),
            &[json!("orders"), json!("public.ORDERS"), json!("customers")],
            " Who ordered ",
        );
        let Some(UiAction::ShowTables { tables, caption }) = output.ui else {
            panic!("no diagram: {output:?}");
        };
        assert_eq!(caption, "Who ordered");
        let mut names: Vec<_> = tables_of(&tables).map(|(_, t)| t.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["customers", "orders"]);
        let bad = show_in_diagram(&shop(), &[json!("orders"), json!("nope"), json!(3)], "x");
        assert!(bad.is_error);
        assert!(bad.content.contains("`nope`") && bad.content.contains("must be strings"));
        assert!(show_in_diagram(&shop(), &[], "x").is_error);
    }

    #[test]
    fn group_domains_validates_groups_and_counts_the_rest() {
        let output = group_domains(
            &shop(),
            &[
                json!({ "name": "Sales", "tables": ["orders", "order_items"] }),
                json!({ "name": "Catalog", "tables": ["products", "categories"] }),
            ],
        );
        assert!(output
            .content
            .contains("2 groups, plus 3 tables in \"Other\""));
        let Some(UiAction::SetGroups(groups)) = output.ui else {
            panic!("expected groups");
        };
        assert_eq!(groups[0].tables, ["public.orders", "public.order_items"]);

        let twice = group_domains(
            &shop(),
            &[
                json!({ "name": "A", "tables": ["orders"] }),
                json!({ "name": "B", "tables": ["orders"] }),
            ],
        );
        assert!(twice.content.contains("more than one group"));
        let reserved = group_domains(&shop(), &[json!({ "name": "other", "tables": ["tags"] })]);
        assert!(reserved.is_error);
        assert!(group_domains(&shop(), &[json!({ "name": "A", "tables": ["nope"] })]).is_error);
    }

    #[test]
    fn propose_note_resolves_its_target() {
        let output = propose_note(&shop(), "Orders", Some("CUSTOMER_ID"), " who placed it ");
        assert_eq!(
            output.ui,
            Some(UiAction::SaveNote(Note {
                target: "public.orders.customer_id".into(),
                text: "who placed it".into(),
                author: NoteAuthor::Agent,
                created_at: 0,
            }))
        );
        let on_table = propose_note(&shop(), "orders", Some(" "), "x");
        assert!(
            matches!(on_table.ui, Some(UiAction::SaveNote(ref n)) if n.target == "public.orders")
        );
        assert!(propose_note(&shop(), "orders", Some("nope"), "x").is_error);
        assert!(propose_note(&shop(), "orders", None, "  ").is_error);
    }

    #[tokio::test]
    async fn new_tools_require_their_arguments() {
        for (tool, args, field) in [
            (ToolType::FindJoinPath, json!({ "to": "a" }), "`from`"),
            (ToolType::FindJoinPath, json!({ "from": "a" }), "`to`"),
            (ToolType::ShowInDiagram, json!({}), "`tables`"),
            (ToolType::GroupDomains, json!({}), "`groups`"),
            (ToolType::ProposeNote, json!({ "text": "x" }), "`table`"),
        ] {
            let output = executor().execute(tool, &args).await;
            assert!(
                output.is_error && output.content.contains(field),
                "{}",
                tool.name()
            );
        }
    }

    fn group(name: &str, tables: &[&str]) -> DomainGroup {
        DomainGroup {
            name: name.to_string(),
            tables: tables.iter().map(|t| (*t).to_string()).collect(),
        }
    }

    #[test]
    fn read_groups_lists_groups_and_the_rest() {
        let snapshot = shop();
        assert_eq!(
            read_groups(&snapshot, &[], None).content,
            "No groups have been made on the diagram yet."
        );
        let groups = [
            group(
                "Sales",
                &["public.orders", "public.order_items", "public.gone"],
            ),
            group("Catalog", &["public.products", "public.categories"]),
        ];
        let all = read_groups(&snapshot, &groups, None);
        assert!(!all.is_error);
        assert_eq!(
            all.content,
            "Sales: public.orders, public.order_items\n\
             Catalog: public.products, public.categories\n\
             Not in a group: public.customers, public.addresses, public.tags"
        );
        assert_eq!(
            read_groups(&snapshot, &groups, Some("sales")).content,
            "Sales: public.orders, public.order_items"
        );
        let unknown = read_groups(&snapshot, &groups, Some("Billing"));
        assert!(unknown.is_error);
        assert!(
            unknown.content.contains("Sales, Catalog"),
            "{}",
            unknown.content
        );
    }

    fn note_by(target: &str, text: &str, author: NoteAuthor) -> Note {
        Note {
            target: target.to_string(),
            text: text.to_string(),
            author,
            created_at: 0,
        }
    }

    #[test]
    fn read_notes_lists_all_or_one_table() {
        let snapshot = shop();
        assert_eq!(
            read_notes(&snapshot, &[], None).content,
            "No notes saved yet."
        );
        let notes = [
            note_by("public.orders.id", "never reused", NoteAuthor::User),
            note_by(
                "public.customers",
                "test accounts have @example.com",
                NoteAuthor::Agent,
            ),
            note_by(
                "public.orders",
                "soft-deleted via deleted_at",
                NoteAuthor::User,
            ),
        ];
        assert_eq!(
            read_notes(&snapshot, &notes, None).content,
            "public.orders:\n\
             - public.orders.id (user): never reused\n\
             - public.orders (user): soft-deleted via deleted_at\n\
             public.customers:\n\
             - public.customers (agent): test accounts have @example.com"
        );
        let orders = read_notes(&snapshot, &notes, Some("ORDERS"));
        assert!(!orders.content.contains("customers"), "{}", orders.content);
        assert!(orders.content.contains("never reused"));
        assert_eq!(
            read_notes(&snapshot, &notes, Some("tags")).content,
            "No notes on public.tags."
        );
        assert!(read_notes(&snapshot, &notes, Some("nope")).is_error);
    }

    #[test]
    fn read_notes_caps_a_long_listing() {
        let snapshot = shop();
        let long = "x".repeat(MAX_NOTES_LISTING_CHARS / 2);
        let notes = [
            note_by("public.orders", &long, NoteAuthor::User),
            note_by("public.customers", &long, NoteAuthor::User),
            note_by("public.tags", "short", NoteAuthor::User),
        ];
        let listing = read_notes(&snapshot, &notes, None).content;
        assert!(listing.starts_with("public.orders:"), "{listing}");
        assert!(
            listing.ends_with("(1 more note left out; pass `table` to narrow)"),
            "{listing}"
        );
        assert!(listing.contains("public.tags"), "{listing}");
    }
}
