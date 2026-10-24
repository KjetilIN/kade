//! The tools that read what the user set up around the schema:
//! `read_groups` and `read_notes`.

use std::fmt::Write as _;

use super::lookup::resolve_table_key;
use super::output::ToolOutput;
use crate::db::schema::table_key;
use crate::db::schema::SchemaSnapshot;
use crate::state::diagram::DomainGroup;
use crate::state::notes::{Note, NoteAuthor};

/// A full notes listing stops adding tables once it's this long.
const MAX_NOTES_LISTING_CHARS: usize = 4000;

/// `wanted` trimmed, unless that leaves nothing.
fn non_empty(wanted: Option<&str>) -> Option<&str> {
    wanted.map(str::trim).filter(|w| !w.is_empty())
}

/// `read_groups`: the diagram's groups with their tables, or the one named
/// `wanted`. Tables dropped since they were grouped are left out.
pub fn read_groups(
    snapshot: &SchemaSnapshot,
    groups: &[DomainGroup],
    wanted: Option<&str>,
) -> ToolOutput {
    if groups.is_empty() {
        return ToolOutput::ok("No groups have been made on the diagram yet.", false);
    }
    let present: Vec<String> = snapshot
        .tables()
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
    if let Some(wanted) = non_empty(wanted) {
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

/// `read_notes`: the notes on one table (`wanted`), or all of them, grouped
/// by table in the order their first note was saved.
pub fn read_notes(snapshot: &SchemaSnapshot, notes: &[Note], wanted: Option<&str>) -> ToolOutput {
    let only = match non_empty(wanted).map(|wanted| resolve_table_key(snapshot, wanted)) {
        Some(Ok(key)) => Some(key),
        Some(Err(error)) => return ToolOutput::error(error),
        None => None,
    };
    let mut tables: Vec<&str> = Vec::new();
    for note in notes {
        let table = note.table();
        if only.as_deref().is_none_or(|key| key == table) && !tables.contains(&table) {
            tables.push(table);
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
        let (block, count) = notes_block(notes, table);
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

/// `table`'s heading and one line per note on it, and how many notes that
/// is.
fn notes_block(notes: &[Note], table: &str) -> (String, usize) {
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
    (block, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::shop;

    fn group(name: &str, tables: &[&str]) -> DomainGroup {
        DomainGroup {
            name: name.to_string(),
            tables: tables.iter().map(|t| (*t).to_string()).collect(),
        }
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

    #[test]
    fn a_group_whose_tables_are_all_gone_says_so() {
        let groups = [group("Old", &["public.gone"])];
        assert_eq!(
            read_groups(&shop(), &groups, Some(" old ")).content,
            "Old: (no tables)"
        );
    }

    #[test]
    fn a_blank_group_name_lists_every_group() {
        let groups = [group("Sales", &["public.orders"])];
        assert!(read_groups(&shop(), &groups, Some("  "))
            .content
            .starts_with("Sales: public.orders\nNot in a group:"));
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

    #[test]
    fn several_left_out_notes_are_plural() {
        let long = "x".repeat(MAX_NOTES_LISTING_CHARS);
        let notes = [
            note_by("public.orders", "short", NoteAuthor::User),
            note_by("public.customers", &long, NoteAuthor::User),
            note_by("public.customers", "second", NoteAuthor::Agent),
        ];
        assert!(read_notes(&shop(), &notes, None)
            .content
            .ends_with("(2 more notes left out; pass `table` to narrow)"));
    }
}
