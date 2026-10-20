use serde_json::json;

use crate::agent::tools::effect::{PermissionMode, ToolEffect};
use crate::sql::classify::classify_sql;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolType {
    SelectQuery,
    ReadSchema,
    ReadTableColumns,
    /// Runs one statement that may write. Each call waits for the user's
    /// approval unless they allowed destructive queries.
    ExecuteStatement,
}

impl ToolType {
    pub const ALL: [Self; 4] = [
        Self::SelectQuery,
        Self::ReadSchema,
        Self::ReadTableColumns,
        Self::ExecuteStatement,
    ];

    /// The name the model calls this tool by.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SelectQuery => "select_query",
            Self::ReadSchema => "read_schema",
            Self::ReadTableColumns => "read_table_columns",
            Self::ExecuteStatement => "execute_statement",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }

    /// How much this call can change — what permission checks are based on.
    /// `SelectQuery` is read-only by construction: it rejects non-read SQL
    /// and runs inside a read-only transaction. `ExecuteStatement` is at
    /// least mutating whatever its SQL says, so it never skips the
    /// permission check.
    pub fn effect(self, args: &serde_json::Value) -> ToolEffect {
        match self {
            Self::SelectQuery | Self::ReadSchema | Self::ReadTableColumns => ToolEffect::ReadOnly,
            Self::ExecuteStatement => {
                let sql = args.get("sql").and_then(serde_json::Value::as_str);
                sql.map_or(ToolEffect::Mutating, |sql| classify_sql(sql).into())
                    .max(ToolEffect::Mutating)
            }
        }
    }

    /// Whether the model is told about this tool in `mode`. A write tool the
    /// model can't use would only invite calls that get denied.
    pub const fn offered_in(self, mode: PermissionMode) -> bool {
        !matches!(
            (self, mode),
            (Self::ExecuteStatement, PermissionMode::ReadOnly)
        )
    }

    const fn description(self) -> &'static str {
        match self {
            Self::SelectQuery => {
                "Run one read-only SQL statement (SELECT, WITH, EXPLAIN, SHOW or VALUES) \
                 against the connected Postgres database. It runs inside a read-only \
                 transaction, so writes always fail. Results come back as tab-separated \
                 rows with a header line; large results are truncated, so add LIMIT or \
                 aggregate when you only need a summary."
            }
            Self::ReadSchema => {
                "List every table in the database as `schema.table` with its approximate \
                 row count. Use read_table_columns to see a table's columns."
            }
            Self::ReadTableColumns => {
                "List one table's columns, types and primary key. Call this before writing \
                 queries against a table you haven't seen yet."
            }
            Self::ExecuteStatement => {
                "Run one SQL statement that changes data or the schema (INSERT, UPDATE, \
                 DELETE, MERGE or DDL). Unless the user allowed destructive queries, they \
                 see the exact statement and must approve it before it runs; if they \
                 decline, the result says so. Use select_query for reads."
            }
        }
    }

    fn parameters(self) -> serde_json::Value {
        match self {
            Self::SelectQuery => json!({
                "type": "object",
                "properties": {
                    "sql": {
                        "type": "string",
                        "description": "A single read-only SQL statement."
                    }
                },
                "required": ["sql"]
            }),
            Self::ReadSchema => json!({
                "type": "object",
                "properties": {}
            }),
            Self::ReadTableColumns => json!({
                "type": "object",
                "properties": {
                    "table": {
                        "type": "string",
                        "description": "Table to describe, optionally schema-qualified (`public.users`)."
                    }
                },
                "required": ["table"]
            }),
            Self::ExecuteStatement => json!({
                "type": "object",
                "properties": {
                    "sql": {
                        "type": "string",
                        "description": "A single SQL statement, exactly as it should run."
                    }
                },
                "required": ["sql"]
            }),
        }
    }

    /// Name, description and JSON schema of the arguments, as sent to the model.
    pub fn definition(self) -> rig::completion::ToolDefinition {
        let name = rig::message::ToolName::new(self.name()).expect("tool names are non-empty");
        rig::completion::ToolDefinition::new(name, self.description(), self.parameters())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for tool in ToolType::ALL {
            assert_eq!(ToolType::from_name(tool.name()), Some(tool));
        }
        assert_eq!(ToolType::from_name("drop_table"), None);
    }

    #[test]
    fn only_execute_statement_can_write() {
        let sql = json!({ "sql": "DROP TABLE users" });
        for tool in [
            ToolType::SelectQuery,
            ToolType::ReadSchema,
            ToolType::ReadTableColumns,
        ] {
            assert_eq!(tool.effect(&sql), ToolEffect::ReadOnly);
        }
        assert_eq!(
            ToolType::ExecuteStatement.effect(&sql),
            ToolEffect::Destructive
        );
    }

    #[test]
    fn execute_statement_always_asks_even_for_reads() {
        for args in [json!({ "sql": "SELECT 1" }), json!({})] {
            assert_eq!(
                ToolType::ExecuteStatement.effect(&args),
                ToolEffect::Mutating
            );
        }
    }

    #[test]
    fn the_write_tool_is_only_offered_outside_read_only_mode() {
        assert!(!ToolType::ExecuteStatement.offered_in(PermissionMode::ReadOnly));
        assert!(ToolType::ExecuteStatement.offered_in(PermissionMode::AskBeforeWrite));
        assert!(ToolType::SelectQuery.offered_in(PermissionMode::ReadOnly));
    }

    #[test]
    fn definitions_use_the_wire_name() {
        for tool in ToolType::ALL {
            assert_eq!(tool.definition().name, tool.name());
        }
    }
}
