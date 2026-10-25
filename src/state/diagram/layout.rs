//! Automatic placement of table cards: layered by references, and grouped
//! into non-overlapping regions when the diagram has groups.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::{
    card_height, DiagramLayout, DomainGroup, Point, CARD_WIDTH, GROUP_LABEL_HEIGHT, GROUP_PADDING,
    HEADER_HEIGHT, OTHER_GROUP,
};
use crate::db::schema::{subset, table_key, SchemaSnapshot};

const COLUMN_GAP: f64 = 120.0;
const ROW_GAP: f64 = 40.0;
/// A layer taller than this continues in another column, so a schema of
/// mostly unrelated tables doesn't become one very tall stack.
const WRAP_HEIGHT: f64 = 1600.0;
const GROUP_GAP: f64 = 80.0;
/// Group regions wrap onto a new row past this width.
const GROUPS_ROW_WIDTH: f64 = 2400.0;

impl DiagramLayout {
    /// Layered placement: a table sits one column to the right of the
    /// deepest table it references, so relations read left (parent) to
    /// right (child).
    pub fn auto(snapshot: &SchemaSnapshot) -> Self {
        let heights: HashMap<String, f64> = snapshot
            .keyed_tables()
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
        for (key, _, table) in snapshot.keyed_tables() {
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
        let rest: Vec<String> = snapshot
            .keyed_tables()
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
        let cards = snapshot.keyed_tables().filter_map(|(key, _, table)| {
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
}

/// Each table's referenced tables, limited to tables in the snapshot and
/// excluding self-references (which don't affect layering).
fn parent_map(snapshot: &SchemaSnapshot) -> HashMap<String, Vec<String>> {
    let present: HashSet<String> = snapshot.keyed_tables().map(|(key, _, _)| key).collect();
    snapshot
        .keyed_tables()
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
