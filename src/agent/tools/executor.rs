//! Runs the agent's tool calls: reads each call's arguments, fetches what
//! the tool needs (the schema, query rows, a profile) and hands it to the
//! tool's function.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;

use super::context_tools::{read_groups, read_notes};
use super::diagram_tools::{group_domains, propose_note, show_in_diagram};
use super::format::format_rows;
use super::lookup::resolve_table_key;
use super::output::{ToolOutput, UiAction};
use super::schema_tools::{find_join_path, schema_listing, table_columns};
use super::tool_types::ToolType;
use crate::agent::a2ui::{self, ColumnUse, SchemaRef, UiSpec};
use crate::agent::touched::touched_by;
use crate::db::driver::SqlDriver;
use crate::db::profile;
use crate::db::result::{QueryOutput, TableCell, UNSUPPORTED_VALUE};
use crate::db::schema::{join_paths, SchemaSnapshot};
use crate::sql::classify::{classify_sql, StatementKind};
use crate::sql::statements::split_statements;
use crate::state::diagram::DomainGroup;
use crate::state::notes::{agent_context, Note};
use crate::state::now_secs;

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

/// A call's arguments, read by name.
struct Args<'a>(&'a Value);

impl<'a> Args<'a> {
    fn text(&self, field: &str) -> Option<&'a str> {
        self.0.get(field).and_then(Value::as_str)
    }

    fn list(&self, field: &str) -> Option<&'a [Value]> {
        self.0
            .get(field)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
    }

    fn flag(&self, field: &str) -> bool {
        self.0.get(field).and_then(Value::as_bool).unwrap_or(false)
    }
}

fn missing(field: &str) -> ToolOutput {
    ToolOutput::error(format!("This call is missing its `{field}` argument."))
}

/// The one statement in `sql`, or the error explaining there wasn't exactly
/// one.
fn single_statement(sql: &str) -> Result<String, ToolOutput> {
    let mut statements = split_statements(sql);
    match statements.len() {
        1 => Ok(statements.remove(0)),
        0 => Err(ToolOutput::error(
            "This call didn't include a SQL statement.",
        )),
        count => Err(ToolOutput::error(format!(
            "This call included {count} SQL statements — send one at a time."
        ))),
    }
}

/// What checking a module found: its problems, and the rows each query
/// returned (by bound SQL), which the app can show instead of running the
/// queries again.
#[derive(Debug, Default)]
pub struct ModuleCheck {
    pub errors: Vec<String>,
    pub rows: Vec<(String, QueryOutput)>,
}

/// Whether the columns a module reads are in its query's result, and can
/// be shown: every shown column must decode in every row read.
fn check_columns(
    columns: &[String],
    rows: &[Vec<TableCell>],
    used: &ColumnUse,
) -> Result<(), String> {
    let missing: Vec<_> = used
        .columns
        .iter()
        .filter(|column| !columns.contains(column))
        .map(|column| format!("`{column}`"))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "it returns no column {}; its columns are {}.",
            missing.join(", "),
            columns.join(", ")
        ));
    }
    let undecodable: Vec<_> = columns
        .iter()
        .enumerate()
        .filter(|(index, column)| {
            (used.all || used.columns.contains(column))
                && rows.iter().any(|row| {
                    row.get(*index)
                        .is_some_and(|cell| cell.display() == UNSUPPORTED_VALUE)
                })
        })
        .map(|(_, column)| format!("`{column}`"))
        .collect();
    if undecodable.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the app can't read column {}: cast numbers with ::float8 and dates with ::text.",
            undecodable.join(", ")
        ))
    }
}

/// Whether what a module names exists in `snapshot`.
fn check_schema_ref(snapshot: &SchemaSnapshot, schema_ref: &SchemaRef) -> Result<(), String> {
    match schema_ref {
        SchemaRef::Table(table) => resolve_table_key(snapshot, table).map(|_| ()),
        SchemaRef::Column { table, column } => {
            let key = resolve_table_key(snapshot, table)?;
            let has_column = snapshot
                .table(&key)
                .is_some_and(|info| info.columns.iter().any(|c| c.name == *column));
            if has_column {
                Ok(())
            } else {
                Err(format!("{key} has no column `{column}`."))
            }
        }
        SchemaRef::Path { from, to } => {
            let (from, to) = (
                resolve_table_key(snapshot, from)?,
                resolve_table_key(snapshot, to)?,
            );
            if join_paths(snapshot, &from, &to).is_empty() {
                Err(format!("No foreign-key path connects {from} and {to}."))
            } else {
                Ok(())
            }
        }
    }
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
        let args = Args(args);
        match tool {
            ToolType::SelectQuery => match args.text("sql") {
                Some(sql) => self.select_query(sql).await,
                None => missing("sql"),
            },
            ToolType::ExecuteStatement => match args.text("sql") {
                Some(sql) => self.execute_statement(sql).await,
                None => missing("sql"),
            },
            ToolType::ProfileSchema => self.profile_schema().await,
            ToolType::ReadSchema => {
                let with_relations = args.flag("relations");
                self.with_schema(|snapshot, _| {
                    ToolOutput::ok(schema_listing(snapshot, with_relations), false)
                })
                .await
            }
            ToolType::ReadTableColumns => match args.text("table") {
                Some(table) => {
                    self.with_schema(|snapshot, this| table_columns(snapshot, table, &this.notes))
                        .await
                }
                None => missing("table"),
            },
            ToolType::FindJoinPath => match (args.text("from"), args.text("to")) {
                (Some(from), Some(to)) => {
                    self.with_schema(|snapshot, this| {
                        find_join_path(snapshot, from, to, &this.notes)
                    })
                    .await
                }
                (None, _) => missing("from"),
                (_, None) => missing("to"),
            },
            ToolType::ShowInDiagram => match args.list("tables") {
                Some(tables) => {
                    let caption = args.text("caption").unwrap_or_default();
                    self.with_schema(|snapshot, _| show_in_diagram(snapshot, tables, caption))
                        .await
                }
                None => missing("tables"),
            },
            ToolType::GroupDomains => match args.list("groups") {
                Some(groups) => {
                    self.with_schema(|snapshot, _| group_domains(snapshot, groups))
                        .await
                }
                None => missing("groups"),
            },
            ToolType::ProposeNote => match (args.text("table"), args.text("text")) {
                (Some(table), Some(note)) => {
                    let column = args.text("column");
                    self.with_schema(|snapshot, _| propose_note(snapshot, table, column, note))
                        .await
                }
                (None, _) => missing("table"),
                (_, None) => missing("text"),
            },
            ToolType::ReadGroups => {
                let wanted = args.text("group");
                self.with_schema(|snapshot, this| read_groups(snapshot, &this.groups, wanted))
                    .await
            }
            ToolType::ReadNotes => {
                let wanted = args.text("table");
                self.with_schema(|snapshot, this| read_notes(snapshot, &this.notes, wanted))
                    .await
            }
        }
    }

    /// Checks what an `a2ui` module needs from the database: each query
    /// runs once, read-only, with its params at their defaults, and the
    /// columns components read must be in its result (when it has rows to
    /// tell); `schema_table`s must name real tables. Messages are for the
    /// model.
    pub async fn check_module(&mut self, spec: &UiSpec, cancelled: &AtomicBool) -> ModuleCheck {
        let mut errors = Vec::new();
        let mut rows = Vec::new();

        // First, so the queries a `distribution` implies can be built.
        let refs = a2ui::schema_refs(spec);
        let snapshot = if refs.is_empty() {
            None
        } else {
            match self.fetch_schema().await {
                Ok(snapshot) => {
                    errors
                        .extend(refs.iter().filter_map(|schema_ref| {
                            check_schema_ref(&snapshot, schema_ref).err()
                        }));
                    Some(snapshot)
                }
                Err(output) => {
                    errors.push(output.content);
                    None
                }
            }
        };

        let values = a2ui::defaults(spec);
        let column_uses = a2ui::referenced_columns(spec);
        for (name, sql) in spec.all_queries(snapshot.as_ref()) {
            // Stopped: the turn ends without this answer, so stop querying.
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let column_use = column_uses
                .iter()
                .find_map(|(query, column_use)| (*query == name).then(|| column_use.clone()))
                .unwrap_or_default();
            match self
                .check_module_query(spec, &sql, &values, &column_use)
                .await
            {
                Ok(result) => rows.push(result),
                Err(error) => errors.push(format!("Query `{name}`: {error}")),
            }
        }
        ModuleCheck { errors, rows }
    }

    async fn check_module_query(
        &mut self,
        spec: &UiSpec,
        sql: &str,
        values: &a2ui::ParamValues,
        used: &ColumnUse,
    ) -> Result<(String, QueryOutput), String> {
        let bound = a2ui::bind(spec, sql, values)?;
        let statement = single_statement(&bound).map_err(|output| output.content)?;
        if classify_sql(&statement) != StatementKind::ReadOnly {
            return Err("only a read-only SELECT can be shown in a module.".to_string());
        }
        // Capped while fetching, like the app caps a module's rows, so the
        // rows can be shown as they are.
        let (columns, rows) = self
            .driver
            .query_read_only_capped(&statement, self.query_timeout, self.max_rows)
            .await
            .map_err(|error| error.to_string())?;
        let output = QueryOutput::from_columns_and_rows(columns, &rows);
        let QueryOutput::Table { columns, rows } = &output else {
            return Ok((bound, output));
        };
        check_columns(columns, rows, used)?;
        Ok((bound, output))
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

    /// Runs `run` on a freshly fetched schema, with the executor itself for
    /// its notes and groups.
    async fn with_schema(
        &mut self,
        run: impl FnOnce(&SchemaSnapshot, &Self) -> ToolOutput,
    ) -> ToolOutput {
        match self.fetch_schema().await {
            Ok(snapshot) => run(&snapshot, self),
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
        let statement = match single_statement(sql) {
            Ok(statement) => statement,
            Err(output) => return output,
        };

        match self.driver.query(&statement, self.query_timeout).await {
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
        let statement = match single_statement(sql) {
            Ok(statement) => statement,
            Err(output) => return output,
        };
        if classify_sql(&statement) != StatementKind::ReadOnly {
            return ToolOutput::error(
                "Only read-only statements are allowed here (SELECT, WITH, EXPLAIN, SHOW, TABLE, VALUES).",
            );
        }

        match self
            .driver
            .query_read_only(&statement, self.query_timeout)
            .await
        {
            Ok(rows) => {
                let (mut text, truncated) = format_rows(&rows, self.max_rows);
                text.push_str(&self.notes_for_sql(&statement).await);
                ToolOutput::ok(text, truncated)
            }
            Err(error) => ToolOutput::error(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Every call these tests make is rejected before the driver is used,
    /// so a driver that never connected is enough.
    fn executor() -> ToolExecutor {
        ToolExecutor::new(SqlDriver::disconnected(), Duration::from_secs(1), 50)
    }

    #[tokio::test]
    async fn a_cancelled_module_check_runs_no_queries() {
        let spec: UiSpec = serde_json::from_value(json!({
            "v": 1,
            "queries": {"q": "SELECT 1 AS n"},
            "layout": [{"type": "metric", "label": "n", "query": "q", "column": "n"}]
        }))
        .expect("a valid module");
        // The driver never connected: had the query run, it would have
        // failed and been reported.
        let check = executor().check_module(&spec, &AtomicBool::new(true)).await;
        assert!(check.errors.is_empty() && check.rows.is_empty());
    }

    #[tokio::test]
    async fn module_checks_reject_unsafe_queries_before_connecting() {
        for (sql, expected) in [
            ("DELETE FROM users", "only a read-only"),
            ("/* comment */ DROP TABLE users", "only a read-only"),
            ("SELECT 1; DELETE FROM users", "included 2 SQL statements"),
            ("-- no statement", "didn't include a SQL statement"),
            ("SELECT {{missing}}", "isn't one of the module's params"),
        ] {
            let spec: UiSpec = serde_json::from_value(json!({
                "v": 1,
                "queries": {"q": sql},
                "layout": [{"type": "table", "query": "q"}]
            }))
            .expect("module deserializes");
            let check = executor()
                .check_module(&spec, &AtomicBool::new(false))
                .await;
            assert!(check.rows.is_empty(), "{sql}");
            assert_eq!(check.errors.len(), 1, "{sql}: {:?}", check.errors);
            assert!(
                check.errors[0].starts_with("Query `q`: ") && check.errors[0].contains(expected),
                "{sql}: {:?}",
                check.errors
            );
        }
    }

    #[test]
    fn module_columns_must_exist_and_decode() {
        let columns = vec!["name".to_string(), "price".to_string()];
        let rows = vec![
            vec![TableCell::text("a"), TableCell::integer(1)],
            vec![TableCell::text("b"), TableCell::text(UNSUPPORTED_VALUE)],
        ];
        let named = |names: &[&str]| ColumnUse {
            all: false,
            columns: names.iter().map(|name| (*name).to_string()).collect(),
        };
        assert!(check_columns(&columns, &rows, &named(&["name"])).is_ok());
        assert!(check_columns(&columns, &rows, &named(&["nope"]))
            .is_err_and(|error| error.contains("no column `nope`")));
        // A later row's undecodable cell counts too.
        assert!(check_columns(&columns, &rows, &named(&["price"]))
            .is_err_and(|error| error.contains("`price`")));
        // A table showing every column checks them all.
        let all = ColumnUse {
            all: true,
            columns: Vec::new(),
        };
        assert!(check_columns(&columns, &rows, &all).is_err_and(|error| error.contains("`price`")));
        // Empty results still know their columns.
        assert!(check_columns(&columns, &[], &named(&["nope"])).is_err());
    }

    #[test]
    fn module_schema_refs_are_checked_against_the_schema() {
        let shop = crate::db::schema::test_support::shop();
        assert!(check_schema_ref(&shop, &SchemaRef::Table("orders".into())).is_ok());
        assert!(check_schema_ref(&shop, &SchemaRef::Table("nope".into())).is_err());
        assert!(check_schema_ref(
            &shop,
            &SchemaRef::Column {
                table: "addresses".into(),
                column: "customer_id".into()
            }
        )
        .is_ok());
        assert_eq!(
            check_schema_ref(
                &shop,
                &SchemaRef::Column {
                    table: "addresses".into(),
                    column: "zip".into()
                }
            ),
            Err("public.addresses has no column `zip`.".into())
        );
        assert!(check_schema_ref(
            &shop,
            &SchemaRef::Path {
                from: "order_items".into(),
                to: "customers".into()
            }
        )
        .is_ok());
    }

    #[test]
    fn limits_can_be_changed_after_creation() {
        let mut executor = executor();
        executor.set_limits(Duration::from_secs(9), 7);
        assert_eq!(executor.query_timeout, Duration::from_secs(9));
        assert_eq!(executor.max_rows, 7);
    }

    #[test]
    fn exactly_one_statement_is_accepted() {
        assert_eq!(single_statement("SELECT 1;"), Ok("SELECT 1".to_string()));
        assert!(single_statement("").is_err());
        assert!(single_statement("SELECT 1; SELECT 2").is_err());
    }

    #[test]
    fn args_read_text_lists_and_flags() {
        let value = json!({ "sql": "x", "tables": ["a"], "relations": true, "n": 1 });
        let args = Args(&value);
        assert_eq!(args.text("sql"), Some("x"));
        assert_eq!(args.text("n"), None);
        assert_eq!(args.list("tables").map(<[Value]>::len), Some(1));
        assert!(args.flag("relations"));
        assert!(!args.flag("missing"));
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

    #[tokio::test]
    async fn execute_statement_checks_its_sql_first() {
        let missing = executor()
            .execute(ToolType::ExecuteStatement, &json!({}))
            .await;
        assert!(missing.content.contains("`sql`"));
        let two = executor()
            .execute(
                ToolType::ExecuteStatement,
                &json!({ "sql": "DELETE FROM a; DELETE FROM b" }),
            )
            .await;
        assert!(two.content.contains("included 2 SQL statements"));
    }

    #[tokio::test]
    async fn new_tools_require_their_arguments() {
        for (tool, args, field) in [
            (ToolType::FindJoinPath, json!({ "to": "a" }), "`from`"),
            (ToolType::FindJoinPath, json!({ "from": "a" }), "`to`"),
            (ToolType::ShowInDiagram, json!({}), "`tables`"),
            (ToolType::GroupDomains, json!({}), "`groups`"),
            (ToolType::ProposeNote, json!({ "text": "x" }), "`table`"),
            (ToolType::ProposeNote, json!({ "table": "x" }), "`text`"),
        ] {
            let output = executor().execute(tool, &args).await;
            assert!(
                output.is_error && output.content.contains(field),
                "{}",
                tool.name()
            );
        }
    }

    #[tokio::test]
    async fn schema_tools_report_a_failed_schema_read() {
        let output = executor().execute(ToolType::ReadSchema, &json!({})).await;
        assert!(output.is_error);
        assert!(output.content.starts_with("Couldn't read the schema"));
    }
}
