use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::db::schema::{SchemaSnapshot, TableInfo};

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
        if kept.positions.is_empty() {
            return Self::auto(snapshot);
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
}
