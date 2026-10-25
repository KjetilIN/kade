//! Editing the diagram's groups and saved views.

use std::collections::HashSet;

use super::{
    DiagramLayout, DomainGroup, GroupRegion, SavedView, GROUP_LABEL_HEIGHT, GROUP_PADDING,
};
use crate::db::schema::{subset, SchemaSnapshot};

impl DiagramLayout {
    /// The region behind each group, sized to its cards where they are now,
    /// so dragging a card moves the region's edge with it.
    pub fn group_regions(&self, snapshot: &SchemaSnapshot) -> Vec<GroupRegion> {
        self.groups
            .iter()
            .enumerate()
            .filter_map(|(index, group)| {
                let keys: HashSet<String> = group.tables.iter().cloned().collect();
                let (min, max) = self.bounds(&subset(snapshot, &keys))?;
                Some(GroupRegion {
                    name: group.name.clone(),
                    index,
                    x: min.x - GROUP_PADDING,
                    y: min.y - GROUP_PADDING - GROUP_LABEL_HEIGHT,
                    width: 2.0f64.mul_add(GROUP_PADDING, max.x - min.x),
                    height: 2.0f64.mul_add(GROUP_PADDING, max.y - min.y) + GROUP_LABEL_HEIGHT,
                })
            })
            .collect()
    }

    /// The name of the group `key` is in, if any.
    pub fn group_of(&self, key: &str) -> Option<&str> {
        self.groups
            .iter()
            .find(|group| group.tables.iter().any(|table| table == key))
            .map(|group| group.name.as_str())
    }

    /// Moves `keys` into the group named `name`, creating it when it doesn't
    /// exist, and drops groups left empty.
    pub fn move_to_group(&mut self, keys: &[String], name: &str) {
        for group in &mut self.groups {
            group.tables.retain(|table| !keys.contains(table));
        }
        match self.groups.iter_mut().find(|group| group.name == name) {
            Some(group) => group.tables.extend(keys.iter().cloned()),
            None => self.groups.push(DomainGroup {
                name: name.to_string(),
                tables: keys.to_vec(),
            }),
        }
        self.groups.retain(|group| !group.tables.is_empty());
    }

    /// Takes `keys` out of every group, and drops groups left empty.
    pub fn remove_from_groups(&mut self, keys: &[String]) {
        for group in &mut self.groups {
            group.tables.retain(|table| !keys.contains(table));
        }
        self.groups.retain(|group| !group.tables.is_empty());
    }

    /// Renames a group; `false` when there's no such group or the new name
    /// is blank or already taken.
    pub fn rename_group(&mut self, from: &str, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || (to != from && self.groups.iter().any(|group| group.name == to)) {
            return false;
        }
        match self.groups.iter_mut().find(|group| group.name == from) {
            Some(group) => {
                group.name = to.to_string();
                true
            }
            None => false,
        }
    }

    /// Saves a view under `name`, replacing one with the same name.
    pub fn save_view(&mut self, view: SavedView) {
        match self.views.iter_mut().find(|saved| saved.name == view.name) {
            Some(saved) => *saved = view,
            None => self.views.push(view),
        }
    }

    pub fn delete_view(&mut self, name: &str) {
        self.views.retain(|view| view.name != name);
    }

    /// Drops tables that no longer exist from every group, then any group
    /// left empty. Views keep their tables, since a table may come back.
    pub(super) fn prune_groups(&mut self, snapshot: &SchemaSnapshot) {
        let present: HashSet<String> = snapshot.keyed_tables().map(|(key, _, _)| key).collect();
        for group in &mut self.groups {
            group.tables.retain(|table| present.contains(table));
        }
        self.groups.retain(|group| !group.tables.is_empty());
    }
}
