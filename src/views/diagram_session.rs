//! Diagram state shared by the project page, the Diagram tab and the
//! agent. Lives on the project page so it survives switching tabs (the
//! Diagram tab unmounts) and so agent tool results can change it while the
//! tab isn't showing. Provided as a context.

use std::collections::HashSet;

use dioxus::prelude::*;

use crate::agent::message::{SelectionContext, ToolCallId};
use crate::agent::tools::output::UiAction;
use crate::db::profile::Profile;
use crate::db::schema::SchemaSnapshot;
use crate::db::schema_graph::{subset, JoinPath};
use crate::state::diagram::{DiagramLayout, Point, SavedView};
use crate::state::notes::ProjectNotes;
use crate::state::profile_cache;

/// The diagram narrowed to a few tables (#214): opened by the agent's
/// `show_in_diagram`, or from a saved view.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveView {
    pub tables: Vec<String>,
    pub caption: String,
    /// The view's own layout; never saved over the main one.
    pub layout: DiagramLayout,
    /// Set once the view is saved (or when it was opened from a saved one).
    pub saved_as: Option<String>,
}

/// A question about diagram tables for the agent (#212). `prompt: None`
/// means "Custom…": put a draft in the composer instead of sending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskRequest {
    pub prompt: Option<String>,
    pub tables: Vec<String>,
}

#[derive(Clone, Copy)]
pub struct DiagramSession {
    project_id: Signal<String>,
    pub layout: Signal<DiagramLayout>,
    /// The snapshot `layout` was last merged with.
    pub synced: Signal<Option<SchemaSnapshot>>,
    pub notes: Signal<ProjectNotes>,
    pub profile: Signal<Option<Profile>>,
    pub overlay: Signal<bool>,
    pub profiling: Signal<bool>,
    /// Selected `schema.table` keys, in the order they were picked.
    pub selection: Signal<Vec<String>>,
    pub pan: Signal<Point>,
    pub zoom: Signal<f64>,
    pub fit_requested: Signal<bool>,
    pub join_path: Signal<Option<JoinPath>>,
    pub view: Signal<Option<ActiveView>>,
    /// The step of the agent's trail being replayed; `None` shows the whole
    /// latest run.
    pub replay: Signal<Option<usize>>,
    pub ask: Signal<Option<AskRequest>>,
    /// Tables attached to the next agent message by "Custom…".
    pub attached: Signal<Option<SelectionContext>>,
    /// A draft "Custom…" puts in the composer.
    pub agent_draft: Signal<Option<String>>,
    /// A tool call to show in the Agent tab, set from the trail.
    pub show_call: Signal<Option<ToolCallId>>,
    /// Tool calls whose `UiAction` was applied, so each applies once.
    applied: Signal<HashSet<ToolCallId>>,
}

pub fn use_diagram_session(project_id: &str) -> DiagramSession {
    let id = project_id.to_string();
    let (layout_id, notes_id, profile_id) = (id.clone(), id.clone(), id.clone());
    let session = DiagramSession {
        project_id: use_signal(|| id),
        layout: use_signal(|| DiagramLayout::load(&layout_id)),
        synced: use_signal(|| None),
        notes: use_signal(|| ProjectNotes::load(&notes_id)),
        profile: use_signal(|| profile_cache::load(&profile_id)),
        overlay: use_signal(|| false),
        profiling: use_signal(|| false),
        selection: use_signal(Vec::new),
        pan: use_signal(|| Point { x: 24.0, y: 24.0 }),
        zoom: use_signal(|| 1.0),
        fit_requested: use_signal(|| true),
        join_path: use_signal(|| None),
        view: use_signal(|| None),
        replay: use_signal(|| None),
        ask: use_signal(|| None),
        attached: use_signal(|| None),
        agent_draft: use_signal(|| None),
        show_call: use_signal(|| None),
        applied: use_signal(HashSet::new),
    };
    use_context_provider(|| session)
}

pub fn use_diagram() -> DiagramSession {
    use_context::<DiagramSession>()
}

/// Adds `key` to the selection, or takes it out when it's already in.
pub fn toggle(selection: &mut Vec<String>, key: &str) {
    if let Some(index) = selection.iter().position(|k| k == key) {
        selection.remove(index);
    } else {
        selection.push(key.to_string());
    }
}

/// What changed in the app because of a tool's `UiAction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// Nothing to show.
    Quietly,
    /// The Diagram tab should come up.
    ShowDiagram,
}

impl DiagramSession {
    fn id(self) -> String {
        self.project_id.peek().clone()
    }

    pub fn save_layout(self) -> Result<(), String> {
        self.layout
            .peek()
            .save(&self.id())
            .map_err(|error| format!("Could not save the diagram layout: {error}"))
    }

    pub fn save_notes(self) -> Result<(), String> {
        self.notes
            .peek()
            .save(&self.id())
            .map_err(|error| format!("Could not save the notes: {error}"))
    }

    pub fn set_profile(mut self, profile: Profile) -> Result<(), String> {
        let saved = profile_cache::save(&self.id(), &profile);
        self.profile.set(Some(profile));
        self.overlay.set(true);
        saved.map_err(|error| format!("Could not cache the profile: {error}"))
    }

    /// Narrows the diagram to `tables`, laid out on their own.
    pub fn open_view(
        mut self,
        tables: Vec<String>,
        caption: String,
        saved_as: Option<String>,
        snapshot: Option<&SchemaSnapshot>,
    ) {
        // Tables dropped since a view was saved are left out.
        let tables: Vec<String> = match snapshot {
            Some(snapshot) => {
                let present: HashSet<String> = crate::db::schema_graph::tables_of(snapshot)
                    .map(|(schema, table)| crate::db::schema_graph::table_key(schema, &table.name))
                    .collect();
                tables
                    .into_iter()
                    .filter(|key| present.contains(key))
                    .collect()
            }
            None => tables,
        };
        let keys: HashSet<String> = tables.iter().cloned().collect();
        let layout = snapshot.map_or_else(DiagramLayout::default, |snapshot| {
            DiagramLayout::auto(&subset(snapshot, &keys))
        });
        self.view.set(Some(ActiveView {
            tables,
            caption,
            layout,
            saved_as,
        }));
        self.selection.set(Vec::new());
        self.fit_requested.set(true);
    }

    pub fn save_view(mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        let Some(view) = self.view.peek().clone() else {
            return Ok(());
        };
        if name.is_empty() {
            return Err("Give the view a name to save it.".to_string());
        }
        self.layout.with_mut(|layout| {
            layout.save_view(SavedView {
                name: name.to_string(),
                caption: view.caption.clone(),
                tables: view.tables.clone(),
            });
        });
        self.view.with_mut(|view| {
            if let Some(view) = view {
                view.saved_as = Some(name.to_string());
            }
        });
        self.save_layout()
    }

    /// Applies the `UiAction` of every finished tool call not applied yet.
    /// Returns whether the Diagram tab should come up, and any errors.
    pub fn apply_new(
        mut self,
        calls: Vec<(ToolCallId, UiAction)>,
        snapshot: Option<&SchemaSnapshot>,
    ) -> (bool, Vec<String>) {
        let mut show = false;
        let mut errors = Vec::new();
        for (call_id, action) in calls {
            if !self.applied.write().insert(call_id) {
                continue;
            }
            match self.apply(action, snapshot) {
                Ok(Applied::ShowDiagram) => show = true,
                Ok(Applied::Quietly) => {}
                Err(error) => errors.push(error),
            }
        }
        (show, errors)
    }

    fn apply(
        mut self,
        action: UiAction,
        snapshot: Option<&SchemaSnapshot>,
    ) -> Result<Applied, String> {
        match action {
            UiAction::ShowJoinPath(path) => {
                self.join_path.set(Some(path));
                Ok(Applied::Quietly)
            }
            UiAction::ShowView { tables, caption } => {
                self.open_view(tables, caption, None, snapshot);
                Ok(Applied::ShowDiagram)
            }
            UiAction::SetGroups(groups) => {
                self.layout.with_mut(|layout| {
                    layout.groups = groups;
                    if let Some(snapshot) = snapshot {
                        *layout = layout.relayout(snapshot);
                    }
                });
                self.view.set(None);
                self.fit_requested.set(true);
                self.save_layout().map(|()| Applied::ShowDiagram)
            }
            UiAction::SaveNote(note) => {
                self.notes.with_mut(|notes| notes.add(note));
                self.save_notes().map(|()| Applied::Quietly)
            }
            UiAction::Profile(profile) => self.set_profile(profile).map(|()| Applied::Quietly),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_adds_and_removes_keeping_order() {
        let mut selection = vec!["a".to_string()];
        toggle(&mut selection, "b");
        toggle(&mut selection, "c");
        toggle(&mut selection, "a");
        assert_eq!(selection, ["b", "c"]);
    }
}
