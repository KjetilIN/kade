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
    /// Shortest foreign-key path between two tables, drawn on the diagram.
    FindJoinPath,
    /// Opens the diagram on a chosen set of tables with a caption.
    ShowInDiagram,
    /// Clusters the tables into named domains on the diagram.
    GroupDomains,
    /// Pins a note to a table or column. Always waits for the user's
    /// approval, whatever the permission mode, since it becomes context for
    /// every later conversation.
    ProposeNote,
    /// Profiles cardinality and data health with read-only queries.
    ProfileSchema,
}

impl ToolType {
    pub const ALL: [Self; 9] = [
        Self::SelectQuery,
        Self::ReadSchema,
        Self::ReadTableColumns,
        Self::ExecuteStatement,
        Self::FindJoinPath,
        Self::ShowInDiagram,
        Self::GroupDomains,
        Self::ProposeNote,
        Self::ProfileSchema,
    ];

    /// The name the model calls this tool by.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SelectQuery => "select_query",
            Self::ReadSchema => "read_schema",
            Self::ReadTableColumns => "read_table_columns",
            Self::ExecuteStatement => "execute_statement",
            Self::FindJoinPath => "find_join_path",
            Self::ShowInDiagram => "show_in_diagram",
            Self::GroupDomains => "group_domains",
            Self::ProposeNote => "propose_note",
            Self::ProfileSchema => "profile_schema",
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
            Self::SelectQuery
            | Self::ReadSchema
            | Self::ReadTableColumns
            | Self::FindJoinPath
            | Self::ShowInDiagram
            | Self::GroupDomains
            | Self::ProposeNote
            | Self::ProfileSchema => ToolEffect::ReadOnly,
            Self::ExecuteStatement => {
                let sql = args.get("sql").and_then(serde_json::Value::as_str);
                sql.map_or(ToolEffect::Mutating, |sql| classify_sql(sql).into())
                    .max(ToolEffect::Mutating)
            }
        }
    }

    /// Calls that wait for the user whatever the permission mode. These
    /// don't touch the database, so their effect stays read-only and they're
    /// offered in every mode.
    pub const fn needs_user_approval(self) -> bool {
        matches!(self, Self::ProposeNote)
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
                 row count. Pass `relations: true` to also list which tables each one \
                 references. Use read_table_columns to see a table's columns."
            }
            Self::ReadTableColumns => {
                "List one table's columns, types and primary key, the foreign keys it \
                 declares (`references`) and the keys in other tables that point at it \
                 (`referenced by`), plus any notes saved for it. Call this before writing \
                 queries against a table you haven't seen yet."
            }
            Self::ExecuteStatement => {
                "Run one SQL statement that changes data or the schema (INSERT, UPDATE, \
                 DELETE, MERGE or DDL). Unless the user allowed destructive queries, they \
                 see the exact statement and must approve it before it runs; if they \
                 decline, the result says so. Use select_query for reads."
            }
            Self::FindJoinPath => {
                "Find the shortest foreign-key path between two tables, walking keys in \
                 either direction, with the join condition for each hop and a ready \
                 FROM … JOIN clause. Lists alternatives when several paths are equally \
                 short (e.g. billing vs shipping address). Use it before writing a join \
                 across more than one hop. The path is drawn on the user's diagram."
            }
            Self::ShowInDiagram => {
                "Answer visually: switch the user to the schema diagram, showing only the \
                 given tables, laid out automatically, with a one-line caption. Use it when \
                 a picture of a few related tables answers the question better than text."
            }
            Self::GroupDomains => {
                "Group the schema's tables into named domains (e.g. Identity, Catalog, \
                 Orders & Billing) based on foreign keys and names. Every table may appear \
                 in at most one group; tables you leave out go into \"Other\". The diagram \
                 draws each group as a coloured region. Only call this when the user asks."
            }
            Self::ProposeNote => {
                "Propose a short note to pin to a table or column, such as \"amounts are in \
                 cents\" or \"soft-deleted via deleted_at\". The user approves it first; \
                 saved notes are shown on the diagram and given to you whenever you read \
                 that table. Only propose facts you verified."
            }
            Self::ProfileSchema => {
                "Profile how the data actually behaves with read-only, sampled queries: \
                 the observed cardinality of every foreign key (1:1 or 1:N with the average \
                 per parent), orphaned references, mostly-null columns and repeated values \
                 in columns that look unique. Results also appear as an overlay on the \
                 diagram. It can take a while on large schemas."
            }
        }
    }

    #[allow(clippy::too_many_lines)]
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
                "properties": {
                    "relations": {
                        "type": "boolean",
                        "description": "Also list the tables each table references."
                    }
                }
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
            Self::FindJoinPath => json!({
                "type": "object",
                "properties": {
                    "from": {
                        "type": "string",
                        "description": "Start table, optionally schema-qualified."
                    },
                    "to": {
                        "type": "string",
                        "description": "End table, optionally schema-qualified."
                    }
                },
                "required": ["from", "to"]
            }),
            Self::ShowInDiagram => json!({
                "type": "object",
                "properties": {
                    "tables": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Tables to show, optionally schema-qualified."
                    },
                    "caption": {
                        "type": "string",
                        "description": "One line shown above the diagram."
                    }
                },
                "required": ["tables", "caption"]
            }),
            Self::GroupDomains => json!({
                "type": "object",
                "properties": {
                    "groups": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string" },
                                "tables": {
                                    "type": "array",
                                    "items": { "type": "string" }
                                }
                            },
                            "required": ["name", "tables"]
                        }
                    }
                },
                "required": ["groups"]
            }),
            Self::ProposeNote => json!({
                "type": "object",
                "properties": {
                    "table": {
                        "type": "string",
                        "description": "Table the note is about, optionally schema-qualified."
                    },
                    "column": {
                        "type": "string",
                        "description": "Column the note is about; leave out for the whole table."
                    },
                    "text": {
                        "type": "string",
                        "description": "The note, one short sentence."
                    }
                },
                "required": ["table", "text"]
            }),
            Self::ProfileSchema => json!({
                "type": "object",
                "properties": {}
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
        for tool in ToolType::ALL {
            if tool != ToolType::ExecuteStatement {
                assert_eq!(tool.effect(&sql), ToolEffect::ReadOnly, "{}", tool.name());
            }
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
    fn only_propose_note_always_needs_approval_and_it_is_always_offered() {
        for tool in ToolType::ALL {
            assert_eq!(tool.needs_user_approval(), tool == ToolType::ProposeNote);
        }
        for mode in [
            PermissionMode::ReadOnly,
            PermissionMode::AskBeforeWrite,
            PermissionMode::AllowWrites,
        ] {
            assert!(ToolType::ProposeNote.offered_in(mode));
            assert!(ToolType::FindJoinPath.offered_in(mode));
        }
    }

    #[test]
    fn definitions_use_the_wire_name() {
        for tool in ToolType::ALL {
            assert_eq!(tool.definition().name, tool.name());
        }
    }
}
