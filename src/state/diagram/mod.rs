//! The schema diagram's saved state (#214, #217): where each table card
//! sits, the named groups tables are clustered into, and saved views. Saved
//! per project in `~/.kade/projects/<id>/diagram.json`.

mod geometry;
mod groups;
mod layout;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;

pub use geometry::{edge_geometry, EdgeGeometry};

use super::storage;

const FILENAME: &str = "diagram.json";

// Edges are anchored to column rows by arithmetic rather than by measuring the
// DOM, so the card markup must use exactly these sizes.
pub const CARD_WIDTH: f64 = 240.0;
pub const CARD_BORDER: f64 = 1.0;
pub const HEADER_HEIGHT: f64 = 36.0;
pub const ROW_HEIGHT: f64 = 22.0;
pub const CARD_PADDING: f64 = 6.0;

/// Space between a group's cards and the edge of its region; the top also
/// holds the group's name.
pub const GROUP_PADDING: f64 = 24.0;
pub const GROUP_LABEL_HEIGHT: f64 = 28.0;
/// The region tables in no group are gathered into.
pub const OTHER_GROUP: &str = "Other";

#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Where each table card sits on the diagram canvas, keyed by
/// `schema.table`. Saved per project in `~/.kade/projects/<id>/diagram.json`.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DiagramLayout {
    positions: BTreeMap<String, Point>,
    /// Named domains the tables are clustered into (#217). Empty means the
    /// diagram isn't grouped.
    pub groups: Vec<DomainGroup>,
    /// Curated subsets of the diagram the user saved by name (#214).
    pub views: Vec<SavedView>,
}

/// A named domain and the `schema.table` keys in it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DomainGroup {
    pub name: String,
    pub tables: Vec<String>,
}

/// A saved diagram view: a subset of tables and the caption shown above it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SavedView {
    pub name: String,
    pub caption: String,
    pub tables: Vec<String>,
}

/// The box drawn behind a group's cards.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupRegion {
    pub name: String,
    /// Position in `DiagramLayout::groups`, which picks the region's colour.
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[allow(clippy::cast_precision_loss)]
pub fn card_height(column_count: usize) -> f64 {
    2.0f64.mul_add(CARD_BORDER, HEADER_HEIGHT)
        + (column_count as f64).mul_add(ROW_HEIGHT, CARD_PADDING)
}

impl DiagramLayout {
    pub fn load(project_id: &str) -> Self {
        Self::load_from(&storage::base_dir(), project_id)
    }

    pub fn save(&self, project_id: &str) -> std::io::Result<()> {
        self.save_to(&storage::base_dir(), project_id)
    }

    fn load_from(base: &Path, project_id: &str) -> Self {
        storage::load_project_file(base, project_id, FILENAME, "the saved diagram layout")
    }

    fn save_to(&self, base: &Path, project_id: &str) -> std::io::Result<()> {
        storage::save_project_file(base, project_id, FILENAME, self)
    }

    pub fn position(&self, key: &str) -> Option<Point> {
        self.positions.get(key).copied()
    }

    pub fn set_position(&mut self, key: &str, point: Point) {
        self.positions.insert(key.to_string(), point);
    }
}
