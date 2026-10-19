use serde_json::json;

use crate::agent::tools::effect::ToolEffect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolType {
    SelectQuery,
    ReadSchema,
    ReadTableColumns,
}

impl ToolType {
    pub const ALL: [Self; 3] = [Self::SelectQuery, Self::ReadSchema, Self::ReadTableColumns];

    /// The name the model calls this tool by.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SelectQuery => "select_query",
            Self::ReadSchema => "read_schema",
            Self::ReadTableColumns => "read_table_columns",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }

    /// How much this tool can change — what permission checks are based on.
    /// `SelectQuery` is read-only by construction: it rejects non-read SQL
    /// and runs inside a read-only transaction.
    pub const fn effect(self) -> ToolEffect {
        match self {
            Self::SelectQuery | Self::ReadSchema | Self::ReadTableColumns => ToolEffect::ReadOnly,
        }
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
    fn definitions_use_the_wire_name() {
        for tool in ToolType::ALL {
            assert_eq!(tool.definition().name, tool.name());
        }
    }
}
