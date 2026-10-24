//! The tools that change what the diagram shows or keeps: `show_in_diagram`,
//! `group_domains` and `propose_note`. Each checks its input against the
//! schema and hands the change to the app as a [`UiAction`].

use std::collections::HashSet;
use std::fmt::Write as _;

use serde_json::Value;

use super::output::{ToolOutput, UiAction};
use crate::db::schema::SchemaSnapshot;
use crate::db::schema_graph::{resolve_table_key, subset, table_key, tables_of};
use crate::state::diagram::{DomainGroup, OTHER_GROUP};
use crate::state::notes::{Note, NoteAuthor};

/// `show_in_diagram` refuses views bigger than this; a picture of more
/// tables stops answering anything.
const MAX_VIEW_TABLES: usize = 30;

/// Resolves every name in `names`, each key once, or explains which ones
/// don't resolve.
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
pub fn show_in_diagram(snapshot: &SchemaSnapshot, tables: &[Value], caption: &str) -> ToolOutput {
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
    let wanted: HashSet<String> = keys.iter().cloned().collect();
    ToolOutput::ok(
        format!(
            "A diagram of {} is now shown in the chat, under this step.",
            keys.join(", ")
        ),
        false,
    )
    .with_ui(UiAction::ShowTables {
        tables: subset(snapshot, &wanted),
        caption: caption.trim().to_string(),
    })
}

/// `group_domains`: checks the grouping and asks the app to draw it.
pub fn group_domains(snapshot: &SchemaSnapshot, groups: &[Value]) -> ToolOutput {
    let mut result: Vec<DomainGroup> = Vec::new();
    let mut grouped: Vec<String> = Vec::new();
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
                problems.extend(
                    keys.iter()
                        .filter(|key| grouped.contains(key))
                        .map(|key| format!("{key} is in more than one group.")),
                );
                grouped.extend(keys.iter().cloned());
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
        .filter(|key| !grouped.contains(key))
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
pub fn propose_note(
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
        Some(column) => match find_column(snapshot, &key, column) {
            Some(found) => format!("{key}.{found}"),
            None => return ToolOutput::error(format!("{key} has no column named `{column}`.")),
        },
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

/// The real name of `column` (matched ignoring case) on the table `key`.
fn find_column<'a>(snapshot: &'a SchemaSnapshot, key: &str, column: &str) -> Option<&'a str> {
    let (_, table) = tables_of(snapshot).find(|(schema, t)| table_key(schema, &t.name) == key)?;
    table
        .columns
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case(column))
        .map(|c| c.name.as_str())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::db::schema_graph::test_support::shop;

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
    fn show_in_diagram_caps_the_number_of_tables() {
        let many: Vec<_> = (0..=MAX_VIEW_TABLES).map(|_| json!("orders")).collect();
        // The same table repeated is one table, so it's under the cap.
        assert!(!show_in_diagram(&shop(), &many, "x").is_error);
    }

    #[test]
    fn resolve_all_reports_non_string_names() {
        assert_eq!(
            resolve_all(&shop(), [json!(1)].iter()),
            Err("Table names must be strings.".to_string())
        );
        assert_eq!(
            resolve_all(&shop(), [json!("orders"), json!("ORDERS")].iter()),
            Ok(vec!["public.orders".to_string()])
        );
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
    fn group_domains_needs_names_and_tables() {
        let unnamed = group_domains(&shop(), &[json!({ "name": "  ", "tables": ["orders"] })]);
        assert_eq!(unnamed.content, "Every group needs a name.");
        let duplicate = group_domains(
            &shop(),
            &[
                json!({ "name": "Sales", "tables": ["orders"] }),
                json!({ "name": "sales", "tables": ["tags"] }),
            ],
        );
        assert!(duplicate.content.contains("used twice"));
        let empty = group_domains(&shop(), &[json!({ "name": "Empty", "tables": [] })]);
        assert_eq!(
            empty.content,
            "Name at least one group with at least one table."
        );
    }

    #[test]
    fn grouping_every_table_mentions_no_others() {
        let all: Vec<_> = tables_of(&shop())
            .map(|(_, table)| json!(table.name))
            .collect();
        let output = group_domains(&shop(), &[json!({ "name": "All", "tables": all })]);
        assert_eq!(output.content, "The diagram now shows 1 groups.");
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
        assert!(propose_note(&shop(), "nope", None, "x").is_error);
    }
}
