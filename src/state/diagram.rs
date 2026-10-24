use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::db::schema::{SchemaSnapshot, TableInfo};
use crate::db::schema_graph::subset;

use super::storage;

const FILENAME: &str = "diagram.json";

// Edges are anchored to column rows by arithmetic rather than by measuring the
// DOM, so the card markup must use exactly these sizes.
pub const CARD_WIDTH: f64 = 240.0;
pub const CARD_BORDER: f64 = 1.0;
pub const HEADER_HEIGHT: f64 = 36.0;
pub const ROW_HEIGHT: f64 = 22.0;
pub const CARD_PADDING: f64 = 6.0;

const COLUMN_GAP: f64 = 120.0;
const ROW_GAP: f64 = 40.0;
/// A layer taller than this continues in another column, so a schema of
/// mostly unrelated tables doesn't become one very tall stack.
const WRAP_HEIGHT: f64 = 1600.0;
const MIN_CURVE: f64 = 48.0;
/// Space between a group's cards and the edge of its region; the top also
/// holds the group's name.
pub const GROUP_PADDING: f64 = 24.0;
pub const GROUP_LABEL_HEIGHT: f64 = 28.0;
const GROUP_GAP: f64 = 80.0;
/// Group regions wrap onto a new row past this width.
const GROUPS_ROW_WIDTH: f64 = 2400.0;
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

pub fn table_key(schema: &str, table: &str) -> String {
    format!("{schema}.{table}")
}

pub fn tables(snapshot: &SchemaSnapshot) -> impl Iterator<Item = (String, &str, &TableInfo)> {
    snapshot.schemas.iter().flat_map(|schema| {
        schema.tables.iter().map(|table| {
            (
                table_key(&schema.name, &table.name),
                schema.name.as_str(),
                table,
            )
        })
    })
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
        if !storage::is_valid_project_id(project_id) {
            return Self::default();
        }
        let path = storage::project_dir(base, project_id).join(FILENAME);
        let (layout, failure) = storage::load_from(&path);
        if let Some(failure) = failure {
            eprintln!(
                "kade: ignoring the saved diagram layout: {}",
                failure.message
            );
        }
        layout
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

    pub fn position(&self, key: &str) -> Option<Point> {
        self.positions.get(key).copied()
    }

    pub fn set_position(&mut self, key: &str, point: Point) {
        self.positions.insert(key.to_string(), point);
    }

    /// Layered placement: a table sits one column to the right of the
    /// deepest table it references, so relations read left (parent) to
    /// right (child).
    pub fn auto(snapshot: &SchemaSnapshot) -> Self {
        let heights: HashMap<String, f64> = tables(snapshot)
            .map(|(key, _, table)| (key, card_height(table.columns.len())))
            .collect();
        let parents = parent_map(snapshot);
        let mut depth = HashMap::new();
        for key in heights.keys() {
            layer_of(key, &parents, &mut depth, &mut HashSet::new());
        }

        let mut layers: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (key, layer) in depth {
            layers.entry(layer).or_default().push(key);
        }

        let mut layout = Self::default();
        let mut x = 0.0;
        for (_, mut keys) in layers {
            // Barycenter ordering: children line up next to their parents,
            // which keeps edges short and mostly uncrossed.
            let anchor = |key: &String| {
                let ys: Vec<f64> = parents
                    .get(key)
                    .into_iter()
                    .flatten()
                    .filter_map(|parent| layout.position(parent).map(|p| p.y))
                    .collect();
                #[allow(clippy::cast_precision_loss)]
                let mean = (!ys.is_empty()).then(|| ys.iter().sum::<f64>() / ys.len() as f64);
                mean
            };
            keys.sort_by(|a, b| {
                anchor(a)
                    .partial_cmp(&anchor(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.cmp(b))
            });
            let mut column_x = x;
            let mut y = 0.0;
            for key in keys {
                let height = heights.get(&key).copied().unwrap_or(HEADER_HEIGHT);
                if y > 0.0 && y + height > WRAP_HEIGHT {
                    column_x += CARD_WIDTH + COLUMN_GAP;
                    y = 0.0;
                }
                layout.set_position(&key, Point { x: column_x, y });
                y += height + ROW_GAP;
            }
            x = column_x + CARD_WIDTH + COLUMN_GAP;
        }
        layout
    }

    /// Keeps saved positions for tables that still exist, drops the rest,
    /// and places new tables in a column to the right of everything kept.
    pub fn merged(&self, snapshot: &SchemaSnapshot) -> Self {
        let mut kept = Self::default();
        let mut added = Vec::new();
        for (key, _, table) in tables(snapshot) {
            match self.position(&key) {
                Some(point) => kept.set_position(&key, point),
                None => added.push((key, card_height(table.columns.len()))),
            }
        }
        kept.groups.clone_from(&self.groups);
        kept.views.clone_from(&self.views);
        kept.prune_groups(snapshot);
        if kept.positions.is_empty() {
            return kept.relayout(snapshot);
        }

        let right = kept
            .positions
            .values()
            .map(|p| p.x + CARD_WIDTH)
            .fold(f64::MIN, f64::max);
        let top = kept
            .positions
            .values()
            .map(|p| p.y)
            .fold(f64::MAX, f64::min);
        let mut column_x = right + COLUMN_GAP;
        let mut y = top;
        for (key, height) in added {
            if y > top && y - top + height > WRAP_HEIGHT {
                column_x += CARD_WIDTH + COLUMN_GAP;
                y = top;
            }
            kept.set_position(&key, Point { x: column_x, y });
            y += height + ROW_GAP;
        }
        kept
    }

    /// Fresh positions for every table, keeping groups and views: grouped
    /// layout when the diagram has groups, layered layout otherwise.
    #[must_use]
    pub fn relayout(&self, snapshot: &SchemaSnapshot) -> Self {
        let mut fresh = if self.groups.is_empty() {
            Self::auto(snapshot)
        } else {
            Self::auto_grouped(snapshot, &self.groups)
        };
        fresh.groups.clone_from(&self.groups);
        fresh.views.clone_from(&self.views);
        fresh
    }

    /// Lays out each group on its own with `auto`, then places the groups as
    /// side-by-side regions that never overlap. Tables in no group go into a
    /// trailing `OTHER_GROUP` region.
    pub fn auto_grouped(snapshot: &SchemaSnapshot, groups: &[DomainGroup]) -> Self {
        let mut members: Vec<(String, Vec<String>)> = groups
            .iter()
            .map(|group| (group.name.clone(), group.tables.clone()))
            .collect();
        let grouped: HashSet<&String> = groups.iter().flat_map(|group| &group.tables).collect();
        let rest: Vec<String> = tables(snapshot)
            .map(|(key, _, _)| key)
            .filter(|key| !grouped.contains(key))
            .collect();
        if !rest.is_empty() {
            members.push((OTHER_GROUP.to_string(), rest));
        }

        let mut layout = Self::default();
        let (mut x, mut y, mut row_height) = (0.0_f64, 0.0_f64, 0.0_f64);
        for (_, keys) in members {
            let keys: HashSet<String> = keys.into_iter().collect();
            let inner = Self::auto(&subset(snapshot, &keys));
            let Some((min, max)) = inner.bounds(snapshot) else {
                continue;
            };
            let width = 2.0f64.mul_add(GROUP_PADDING, max.x - min.x);
            let height = 2.0f64.mul_add(GROUP_PADDING, max.y - min.y) + GROUP_LABEL_HEIGHT;
            if x > 0.0 && x + width > GROUPS_ROW_WIDTH {
                x = 0.0;
                y += row_height + GROUP_GAP;
                row_height = 0.0;
            }
            for (key, point) in &inner.positions {
                layout.set_position(
                    key,
                    Point {
                        x: x + GROUP_PADDING + point.x - min.x,
                        y: y + GROUP_PADDING + GROUP_LABEL_HEIGHT + point.y - min.y,
                    },
                );
            }
            x += width + GROUP_GAP;
            row_height = row_height.max(height);
        }
        layout
    }

    /// Top-left and bottom-right corners around every placed card, or
    /// `None` when nothing in the snapshot is placed.
    pub fn bounds(&self, snapshot: &SchemaSnapshot) -> Option<(Point, Point)> {
        let cards = tables(snapshot).filter_map(|(key, _, table)| {
            self.position(&key)
                .map(|p| (p, card_height(table.columns.len())))
        });
        cards.fold(None, |acc, (p, height)| {
            let (min, max) = acc.unwrap_or((p, p));
            Some((
                Point {
                    x: min.x.min(p.x),
                    y: min.y.min(p.y),
                },
                Point {
                    x: max.x.max(p.x + CARD_WIDTH),
                    y: max.y.max(p.y + height),
                },
            ))
        })
    }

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
    fn prune_groups(&mut self, snapshot: &SchemaSnapshot) {
        let present: HashSet<String> = tables(snapshot).map(|(key, _, _)| key).collect();
        for group in &mut self.groups {
            group.tables.retain(|table| present.contains(table));
        }
        self.groups.retain(|group| !group.tables.is_empty());
    }
}

/// Each table's referenced tables, limited to tables in the snapshot and
/// excluding self-references (which don't affect layering).
fn parent_map(snapshot: &SchemaSnapshot) -> HashMap<String, Vec<String>> {
    let present: HashSet<String> = tables(snapshot).map(|(key, _, _)| key).collect();
    tables(snapshot)
        .map(|(key, _, table)| {
            let mut parents: Vec<String> = table
                .foreign_keys
                .iter()
                .map(|fk| table_key(&fk.ref_schema, &fk.ref_table))
                .filter(|parent| *parent != key && present.contains(parent))
                .collect();
            parents.sort();
            parents.dedup();
            (key, parents)
        })
        .collect()
}

/// Longest reference chain below `key`. An edge back into a table still on
/// the DFS stack (a reference cycle) is ignored rather than followed forever.
fn layer_of(
    key: &str,
    parents: &HashMap<String, Vec<String>>,
    memo: &mut HashMap<String, usize>,
    on_stack: &mut HashSet<String>,
) -> usize {
    if let Some(layer) = memo.get(key) {
        return *layer;
    }
    if !on_stack.insert(key.to_string()) {
        return 0;
    }
    let mut layer = 0;
    for parent in parents.get(key).into_iter().flatten() {
        if !on_stack.contains(parent) {
            layer = layer.max(layer_of(parent, parents, memo, on_stack) + 1);
        }
    }
    on_stack.remove(key);
    memo.insert(key.to_string(), layer);
    layer
}

#[allow(clippy::cast_precision_loss)]
pub fn column_anchor_y(card: Point, column_index: usize) -> f64 {
    (column_index as f64 + 0.5).mul_add(ROW_HEIGHT, card.y + CARD_BORDER + HEADER_HEIGHT)
}

/// One relation line. `*_dir` is the side the line leaves its card on
/// (`1.0` right, `-1.0` left), which is where the end markers point.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeGeometry {
    pub path: String,
    pub from: Point,
    pub from_dir: f64,
    pub to: Point,
    pub to_dir: f64,
}

/// A bezier from a referencing column's row to the referenced column's row.
/// Cards side by side connect facing sides; overlapping columns of cards
/// (including a self-reference) both exit right and loop around.
pub fn edge_geometry(
    from_card: Point,
    from_row: usize,
    to_card: Point,
    to_row: usize,
) -> EdgeGeometry {
    const SIDE_GAP: f64 = 24.0;
    let (from_dir, to_dir) = if to_card.x >= from_card.x + CARD_WIDTH + SIDE_GAP {
        (1.0, -1.0)
    } else if from_card.x >= to_card.x + CARD_WIDTH + SIDE_GAP {
        (-1.0, 1.0)
    } else {
        (1.0, 1.0)
    };
    let side_x = |card: Point, dir: f64| {
        if dir > 0.0 {
            card.x + CARD_WIDTH
        } else {
            card.x
        }
    };
    let from = Point {
        x: side_x(from_card, from_dir),
        y: column_anchor_y(from_card, from_row),
    };
    let to = Point {
        x: side_x(to_card, to_dir),
        y: column_anchor_y(to_card, to_row),
    };
    let reach = ((to.x - from.x).abs() / 2.0).max(MIN_CURVE);
    let path = format!(
        "M{:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
        from.x,
        from.y,
        from_dir.mul_add(reach, from.x),
        from.y,
        to_dir.mul_add(reach, to.x),
        to.y,
        to.x,
        to.y,
    );
    EdgeGeometry {
        path,
        from,
        from_dir,
        to,
        to_dir,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::float_cmp)]
mod tests {
    use super::*;
    use crate::db::schema::{ColumnInfo, ForeignKeyInfo, SchemaInfo};

    fn table(name: &str, columns: usize, refs: &[&str]) -> TableInfo {
        TableInfo {
            name: name.to_string(),
            columns: (0..columns)
                .map(|i| ColumnInfo {
                    name: format!("c{i}"),
                    data_type: "integer".to_string(),
                    is_primary_key: i == 0,
                })
                .collect(),
            approx_row_count: None,
            foreign_keys: refs
                .iter()
                .map(|target| ForeignKeyInfo {
                    name: format!("{name}_{target}_fkey"),
                    columns: vec!["c1".to_string()],
                    ref_schema: "public".to_string(),
                    ref_table: (*target).to_string(),
                    ref_columns: vec!["c0".to_string()],
                })
                .collect(),
        }
    }

    fn snapshot(tables: Vec<TableInfo>) -> SchemaSnapshot {
        SchemaSnapshot {
            schemas: vec![SchemaInfo {
                name: "public".to_string(),
                tables,
            }],
        }
    }

    fn shop() -> SchemaSnapshot {
        snapshot(vec![
            table("customers", 4, &[]),
            table("orders", 5, &["customers"]),
            table("order_items", 4, &["orders", "products"]),
            table("products", 6, &[]),
            table("tags", 2, &[]),
        ])
    }

    fn x_of(layout: &DiagramLayout, table: &str) -> f64 {
        layout.position(&table_key("public", table)).unwrap().x
    }

    #[test]
    fn auto_layout_places_referenced_tables_left_of_referencing_ones() {
        let layout = DiagramLayout::auto(&shop());
        assert!(x_of(&layout, "customers") < x_of(&layout, "orders"));
        assert!(x_of(&layout, "orders") < x_of(&layout, "order_items"));
        assert!(x_of(&layout, "products") < x_of(&layout, "order_items"));
        assert_eq!(x_of(&layout, "customers"), x_of(&layout, "tags"));
    }

    #[test]
    fn auto_layout_cards_never_overlap() {
        let many: Vec<TableInfo> = (0..40)
            .map(|i| table(&format!("t{i:02}"), 8, &[]))
            .collect();
        let snapshot = snapshot(many);
        let layout = DiagramLayout::auto(&snapshot);
        let boxes: Vec<(Point, f64)> = tables(&snapshot)
            .map(|(key, _, t)| (layout.position(&key).unwrap(), card_height(t.columns.len())))
            .collect();
        for (i, (a, ah)) in boxes.iter().enumerate() {
            for (b, bh) in &boxes[i + 1..] {
                let apart_x = a.x + CARD_WIDTH <= b.x || b.x + CARD_WIDTH <= a.x;
                let apart_y = a.y + ah <= b.y || b.y + bh <= a.y;
                assert!(apart_x || apart_y, "{a:?} overlaps {b:?}");
            }
        }
        // 40 tall cards wrap into several columns instead of one stack.
        assert!(boxes.iter().any(|(p, _)| p.x > 0.0));
    }

    #[test]
    fn auto_layout_is_deterministic() {
        assert_eq!(DiagramLayout::auto(&shop()), DiagramLayout::auto(&shop()));
    }

    #[test]
    fn auto_layout_survives_reference_cycles_and_self_references() {
        let snapshot = snapshot(vec![
            table("a", 3, &["b"]),
            table("b", 3, &["a"]),
            table("employees", 3, &["employees"]),
        ]);
        let layout = DiagramLayout::auto(&snapshot);
        assert_eq!(layout.positions.len(), 3);
        assert_eq!(x_of(&layout, "employees"), 0.0);
    }

    #[test]
    fn merged_keeps_saved_positions_places_new_tables_and_drops_gone_ones() {
        let mut saved = DiagramLayout::default();
        saved.set_position("public.customers", Point { x: 500.0, y: 300.0 });
        saved.set_position("public.dropped", Point { x: 0.0, y: 0.0 });

        let merged = saved.merged(&shop());
        assert_eq!(
            merged.position("public.customers"),
            Some(Point { x: 500.0, y: 300.0 })
        );
        assert_eq!(merged.position("public.dropped"), None);
        assert_eq!(merged.positions.len(), 5);
        assert!(x_of(&merged, "orders") >= 500.0 + CARD_WIDTH);
    }

    #[test]
    fn merged_with_nothing_saved_is_auto_layout() {
        assert_eq!(
            DiagramLayout::default().merged(&shop()),
            DiagramLayout::auto(&shop())
        );
    }

    #[test]
    fn edge_connects_facing_sides_at_the_column_rows() {
        let left = Point { x: 0.0, y: 0.0 };
        let right = Point { x: 400.0, y: 100.0 };

        let edge = edge_geometry(right, 2, left, 0);
        assert_eq!(edge.from.x, 400.0);
        assert_eq!(edge.from_dir, -1.0);
        assert_eq!(edge.to.x, CARD_WIDTH);
        assert_eq!(edge.to_dir, 1.0);
        assert_eq!(edge.from.y, column_anchor_y(right, 2));
        assert_eq!(edge.to.y, CARD_BORDER + HEADER_HEIGHT + ROW_HEIGHT / 2.0);
        assert!(edge.path.starts_with("M400.0 "));
    }

    #[test]
    fn overlapping_cards_and_self_references_loop_out_the_right_side() {
        let card = Point { x: 0.0, y: 0.0 };
        let edge = edge_geometry(card, 3, card, 0);
        assert_eq!((edge.from_dir, edge.to_dir), (1.0, 1.0));
        assert_eq!(edge.from.x, CARD_WIDTH);
    }

    #[test]
    fn layout_round_trips_through_the_project_folder() {
        let base = tempfile::tempdir().unwrap();
        let layout = DiagramLayout::auto(&shop());
        layout.save_to(base.path(), "proj-1").unwrap();

        assert!(base.path().join("projects/proj-1/diagram.json").exists());
        assert_eq!(DiagramLayout::load_from(base.path(), "proj-1"), layout);
        assert_eq!(
            DiagramLayout::load_from(base.path(), "missing"),
            DiagramLayout::default()
        );
    }

    #[test]
    fn invalid_project_ids_never_touch_disk() {
        let base = tempfile::tempdir().unwrap();
        assert!(DiagramLayout::default()
            .save_to(base.path(), "../escape")
            .is_err());
        assert_eq!(
            DiagramLayout::load_from(base.path(), "../escape"),
            DiagramLayout::default()
        );
    }

    fn group(name: &str, tables: &[&str]) -> DomainGroup {
        DomainGroup {
            name: name.to_string(),
            tables: tables.iter().map(|t| format!("public.{t}")).collect(),
        }
    }

    fn overlaps(a: &GroupRegion, b: &GroupRegion) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    #[test]
    fn grouped_layout_keeps_each_group_in_its_own_region() {
        let groups = vec![
            group("Sales", &["orders", "order_items"]),
            group("Catalog", &["products"]),
        ];
        let mut layout = DiagramLayout::auto_grouped(&shop(), &groups);
        layout.groups = groups;
        let regions = layout.group_regions(&shop());
        assert_eq!(regions.len(), 2);
        assert!(!overlaps(&regions[0], &regions[1]));
        // Every table got a place, the ungrouped ones in a trailing "Other" region.
        for (key, _, _) in tables(&shop()) {
            assert!(layout.position(&key).is_some(), "{key}");
        }
        let other_x = layout.position("public.customers").unwrap().x;
        assert!(other_x > regions[0].x + regions[0].width);
        // Cards sit inside their region, below its label.
        let card = layout.position("public.orders").unwrap();
        assert!(card.x >= regions[0].x && card.y >= regions[0].y + GROUP_LABEL_HEIGHT);
    }

    #[test]
    fn regions_follow_cards_that_were_dragged() {
        let mut layout = DiagramLayout::auto_grouped(&shop(), &[group("Catalog", &["products"])]);
        layout.groups = vec![group("Catalog", &["products"])];
        layout.set_position(
            "public.products",
            Point {
                x: 1000.0,
                y: 500.0,
            },
        );
        let region = &layout.group_regions(&shop())[0];
        assert_eq!(region.x, 1000.0 - GROUP_PADDING);
        assert_eq!(region.y, 500.0 - GROUP_PADDING - GROUP_LABEL_HEIGHT);
    }

    #[test]
    fn moving_tables_between_groups_drops_empty_groups() {
        let mut layout = DiagramLayout {
            groups: vec![group("A", &["orders"]), group("B", &["products"])],
            ..DiagramLayout::default()
        };
        layout.move_to_group(&["public.orders".to_string()], "B");
        assert_eq!(layout.groups, [group("B", &["products", "orders"])]);
        layout.move_to_group(&["public.tags".to_string()], "New");
        assert_eq!(layout.group_of("public.tags"), Some("New"));
        assert_eq!(layout.group_of("public.customers"), None);
    }

    #[test]
    fn renaming_a_group_needs_a_free_non_blank_name() {
        let mut layout = DiagramLayout {
            groups: vec![group("A", &["orders"]), group("B", &["products"])],
            ..DiagramLayout::default()
        };
        assert!(!layout.rename_group("A", "B"));
        assert!(!layout.rename_group("A", "  "));
        assert!(!layout.rename_group("Missing", "C"));
        assert!(layout.rename_group("A", " Sales "));
        assert_eq!(layout.groups[0].name, "Sales");
    }

    #[test]
    fn merging_keeps_groups_and_views_but_prunes_dropped_tables() {
        let mut saved = DiagramLayout::auto(&shop());
        saved.groups = vec![group("A", &["orders", "gone"]), group("B", &["gone"])];
        saved.save_view(SavedView {
            name: "v".to_string(),
            caption: "c".to_string(),
            tables: vec!["public.gone".to_string()],
        });
        let merged = saved.merged(&shop());
        assert_eq!(merged.groups, [group("A", &["orders"])]);
        assert_eq!(merged.views, saved.views);
    }

    #[test]
    fn relayout_is_group_aware_and_keeps_groups() {
        let mut layout = DiagramLayout::auto(&shop());
        layout.groups = vec![group("Catalog", &["products"])];
        let fresh = layout.relayout(&shop());
        assert_eq!(fresh.groups, layout.groups);
        assert_eq!(fresh, {
            let mut expected = DiagramLayout::auto_grouped(&shop(), &layout.groups);
            expected.groups.clone_from(&layout.groups);
            expected
        });
    }

    #[test]
    fn views_save_by_name_and_delete() {
        let mut layout = DiagramLayout::default();
        let view = |caption: &str| SavedView {
            name: "Payments".to_string(),
            caption: caption.to_string(),
            tables: vec!["public.orders".to_string()],
        };
        layout.save_view(view("first"));
        layout.save_view(view("second"));
        assert_eq!(layout.views, [view("second")]);
        layout.delete_view("Payments");
        assert!(layout.views.is_empty());
    }

    #[test]
    fn a_layout_saved_before_groups_and_views_still_loads() {
        let old: DiagramLayout =
            serde_json::from_str(r#"{ "positions": { "public.orders": { "x": 1.0, "y": 2.0 } } }"#)
                .unwrap();
        assert_eq!(
            old.position("public.orders"),
            Some(Point { x: 1.0, y: 2.0 })
        );
        assert!(old.groups.is_empty() && old.views.is_empty());
    }
}
