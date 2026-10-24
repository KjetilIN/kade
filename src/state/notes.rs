//! Notes pinned to tables and columns (#218): knowledge like "amounts are in
//! cents" that the user or the agent wrote down once, shown on the diagram
//! and handed to the agent whenever it touches that table. Saved per project
//! in `~/.kade/projects/<id>/notes.json`.

use std::path::Path;

use super::storage;

const FILENAME: &str = "notes.json";

/// Notes handed to the agent in one tool result are cut at about this many
/// characters, so a heavily annotated table can't crowd out the result.
pub const MAX_AGENT_NOTE_CHARS: usize = 1500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NoteAuthor {
    User,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    /// `schema.table` or `schema.table.column`.
    pub target: String,
    pub text: String,
    pub author: NoteAuthor,
    /// Seconds since the epoch; 0 for notes saved before this was kept.
    #[serde(default)]
    pub created_at: u64,
}

impl Note {
    /// The table this note belongs to, as `schema.table`.
    pub fn table(&self) -> &str {
        let mut dots = self.target.match_indices('.').map(|(index, _)| index);
        match (dots.next(), dots.next()) {
            (Some(_), Some(second)) => &self.target[..second],
            _ => &self.target,
        }
    }

    /// The column this note belongs to, if it isn't about the whole table.
    pub fn column(&self) -> Option<&str> {
        let table = self.table();
        self.target
            .get(table.len()..)
            .and_then(|rest| rest.strip_prefix('.'))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ProjectNotes {
    pub notes: Vec<Note>,
}

impl ProjectNotes {
    pub fn load(project_id: &str) -> Self {
        Self::load_from(&storage::base_dir(), project_id)
    }

    pub fn save(&self, project_id: &str) -> std::io::Result<()> {
        self.save_to(&storage::base_dir(), project_id)
    }

    fn load_from(base: &Path, project_id: &str) -> Self {
        if !storage::is_valid_project_id(project_id) {
            return Self::default();
        }
        let path = storage::project_dir(base, project_id).join(FILENAME);
        let (notes, failure) = storage::load_from(&path);
        if let Some(failure) = failure {
            eprintln!("kade: ignoring the saved notes: {}", failure.message);
        }
        notes
    }

    fn save_to(&self, base: &Path, project_id: &str) -> std::io::Result<()> {
        if !storage::is_valid_project_id(project_id) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("invalid project id {project_id:?}"),
            ));
        }
        storage::save_file_in(&storage::project_dir(base, project_id), FILENAME, self)
    }

    /// Adds a note, ignoring blank text and exact duplicates.
    pub fn add(&mut self, note: Note) {
        let text = note.text.trim();
        if text.is_empty()
            || self
                .notes
                .iter()
                .any(|known| known.target == note.target && known.text == text)
        {
            return;
        }
        self.notes.push(Note {
            text: text.to_string(),
            ..note
        });
    }

    /// Replaces the text of the note at `index`; blank text deletes it.
    pub fn edit(&mut self, index: usize, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            self.delete(index);
        } else if let Some(note) = self.notes.get_mut(index) {
            text.clone_into(&mut note.text);
        }
    }

    pub fn delete(&mut self, index: usize) {
        if index < self.notes.len() {
            self.notes.remove(index);
        }
    }

    /// The notes on `table` and its columns with their index, newest first.
    /// Notes with the same time (or none) keep the latest added first.
    pub fn newest_first<'a>(&'a self, table: &'a str) -> Vec<(usize, &'a Note)> {
        let mut found: Vec<_> = self.for_table(table).collect();
        found.sort_by(|(a_index, a), (b_index, b)| {
            b.created_at.cmp(&a.created_at).then(b_index.cmp(a_index))
        });
        found
    }

    /// The notes on `table` and its columns, with their index.
    pub fn for_table<'a>(&'a self, table: &'a str) -> impl Iterator<Item = (usize, &'a Note)> {
        self.notes
            .iter()
            .enumerate()
            .filter(move |(_, note)| note.table() == table)
    }
}

/// The notes on `tables` as the agent sees them, appended to a tool result:
/// one line per note, cut at `MAX_AGENT_NOTE_CHARS`. Empty when none apply.
pub fn agent_context(notes: &[Note], tables: &[String]) -> String {
    let mut lines = Vec::new();
    let mut used = 0;
    for note in notes
        .iter()
        .filter(|note| tables.iter().any(|t| t == note.table()))
    {
        let line = format!("- {}: {}", note.target, note.text);
        if used + line.len() > MAX_AGENT_NOTE_CHARS {
            lines.push("- (more notes left out)".to_string());
            break;
        }
        used += line.len();
        lines.push(line);
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!("\n\nNotes saved for these tables:\n{}", lines.join("\n"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn note(target: &str, text: &str) -> Note {
        Note {
            target: target.to_string(),
            text: text.to_string(),
            author: NoteAuthor::User,
            created_at: 0,
        }
    }

    #[test]
    fn newest_first_orders_by_time_then_by_when_added() {
        let mut notes = ProjectNotes::default();
        for (text, at) in [("old", 10), ("legacy", 0), ("new", 30), ("also new", 30)] {
            notes.add(Note {
                created_at: at,
                ..note("public.orders", text)
            });
        }
        notes.add(note("public.users", "elsewhere"));
        let order: Vec<&str> = notes
            .newest_first("public.orders")
            .into_iter()
            .map(|(_, n)| n.text.as_str())
            .collect();
        assert_eq!(order, ["also new", "new", "old", "legacy"]);
    }

    #[test]
    fn notes_saved_without_a_time_still_load() {
        let old = r#"{"notes":[{"target":"public.orders","text":"x","author":"User"}]}"#;
        let notes: ProjectNotes = serde_json::from_str(old).unwrap();
        assert_eq!(notes.notes[0].created_at, 0);
    }

    #[test]
    fn targets_split_into_table_and_column() {
        assert_eq!(note("public.orders", "x").table(), "public.orders");
        assert_eq!(note("public.orders", "x").column(), None);
        let on_column = note("public.orders.total_cents", "x");
        assert_eq!(on_column.table(), "public.orders");
        assert_eq!(on_column.column(), Some("total_cents"));
    }

    #[test]
    fn add_edit_and_delete() {
        let mut notes = ProjectNotes::default();
        notes.add(note("public.orders", "  soft-deleted via deleted_at "));
        notes.add(note("public.orders", "soft-deleted via deleted_at"));
        notes.add(note("public.orders", "   "));
        assert_eq!(notes.notes.len(), 1);
        assert_eq!(notes.notes[0].text, "soft-deleted via deleted_at");

        notes.edit(0, "amounts are in cents");
        assert_eq!(notes.notes[0].text, "amounts are in cents");
        notes.edit(0, "");
        assert!(notes.notes.is_empty());
        notes.delete(5);
    }

    #[test]
    fn for_table_includes_column_notes_but_not_similar_names() {
        let mut notes = ProjectNotes::default();
        notes.add(note("public.order", "a"));
        notes.add(note("public.order.id", "b"));
        notes.add(note("public.order_items", "c"));
        let found: Vec<_> = notes.for_table("public.order").map(|(i, _)| i).collect();
        assert_eq!(found, [0, 1]);
    }

    #[test]
    fn agent_context_only_covers_the_given_tables_and_is_capped() {
        let notes = vec![
            note("public.orders", "in cents"),
            note("public.users", "never shown"),
        ];
        let context = agent_context(&notes, &["public.orders".to_string()]);
        assert!(context.contains("public.orders: in cents"));
        assert!(!context.contains("never shown"));
        assert_eq!(agent_context(&notes, &[]), "");

        let many: Vec<_> = (0..100)
            .map(|i| {
                note(
                    "public.orders",
                    &format!("note number {i} {}", "x".repeat(40)),
                )
            })
            .collect();
        let context = agent_context(&many, &["public.orders".to_string()]);
        assert!(context.len() < MAX_AGENT_NOTE_CHARS + 200);
        assert!(context.ends_with("(more notes left out)"));
    }

    #[test]
    fn notes_round_trip_through_the_project_folder() {
        let base = tempfile::tempdir().unwrap();
        let mut notes = ProjectNotes::default();
        notes.add(note("public.orders", "in cents"));
        notes.save_to(base.path(), "proj-1").unwrap();
        assert!(base.path().join("projects/proj-1/notes.json").exists());
        assert_eq!(ProjectNotes::load_from(base.path(), "proj-1"), notes);
        assert!(notes.save_to(base.path(), "../escape").is_err());
        assert_eq!(
            ProjectNotes::load_from(base.path(), "../escape"),
            ProjectNotes::default()
        );
    }
}
