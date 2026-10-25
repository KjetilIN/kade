//! What the diagram draws, worked out from the schema and the layout:
//! relation lines, which cards and columns light up, and filtering.

use std::collections::{HashMap, HashSet};

use crate::db::schema::{table_key, TableInfo};
use crate::state::diagram::{edge_geometry, DiagramLayout, EdgeGeometry};

/// How long the crow's foot at a line's referencing end is, in px.
const CROWS_FOOT_LENGTH: f64 = 10.0;
/// How far in from a line's referenced end its bar sits, in px.
const BAR_INSET: f64 = 8.0;
/// Half the height of the crow's foot and the bar, in px.
const MARKER_HALF_HEIGHT: f64 = 5.0;

/// One foreign key between two drawn tables.
pub struct Edge {
    /// `schema.table.key_name`, unique per diagram.
    pub id: String,
    pub from_key: String,
    pub to_key: String,
    pub key_name: String,
    pub from_columns: Vec<String>,
    pub to_columns: Vec<String>,
    pub geometry: EdgeGeometry,
}

impl Edge {
    /// Whether the line touches the table `key` at either end.
    pub fn touches(&self, key: &str) -> bool {
        self.from_key == key || self.to_key == key
    }
}

/// How a table card is highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emphasis {
    Normal,
    Focus,
    Selected,
    Path,
    Neighbour,
}

impl Emphasis {
    /// The card's border (and ring/shadow) classes.
    pub const fn card_class(self) -> &'static str {
        match self {
            Self::Focus => "border-accent shadow-lg",
            Self::Selected => "border-accent ring-2 ring-accent/40",
            Self::Path => "border-success shadow-lg ring-2 ring-success/40",
            Self::Neighbour => "border-accent-border",
            Self::Normal => "border-border",
        }
    }
}

/// What the diagram is drawing attention to right now.
pub struct Highlight<'a> {
    /// The hovered card, else the only selected one.
    pub focus: Option<&'a str>,
    pub selected: &'a [String],
    /// Tables on the agent's join path, if one is showing.
    pub path_tables: Option<&'a HashSet<&'a str>>,
    /// Tables a relation line connects to the focus.
    pub neighbours: &'a HashSet<String>,
    /// Tables the filter matches.
    pub matching: &'a HashSet<&'a str>,
}

impl Highlight<'_> {
    /// How the card for `key` is highlighted. `notes_open` is whether the
    /// notes panel shows this table.
    pub fn emphasis(&self, key: &str, notes_open: bool) -> Emphasis {
        let is_selected = self.selected.iter().any(|selected| selected == key);
        if (self.focus == Some(key) || notes_open) && !is_selected {
            Emphasis::Focus
        } else if is_selected {
            Emphasis::Selected
        } else if self.path_tables.is_some_and(|path| path.contains(key)) {
            Emphasis::Path
        } else if self.neighbours.contains(key) {
            Emphasis::Neighbour
        } else {
            Emphasis::Normal
        }
    }

    /// Whether the card for `key` fades into the background: it isn't the
    /// focus or next to it, isn't on the join path, or doesn't match the
    /// filter — whichever applies first.
    pub fn dimmed(&self, key: &str) -> bool {
        let is_selected = self.selected.iter().any(|selected| selected == key);
        match (self.focus, self.path_tables) {
            (Some(focus), _) => focus != key && !self.neighbours.contains(key) && !is_selected,
            (None, Some(path)) => !path.contains(key),
            (None, None) => !self.matching.contains(key),
        }
    }
}

/// Whether `table` (as `key`) matches the filter text, by table or column
/// name. An empty needle matches everything.
pub fn matches_filter(key: &str, table: &TableInfo, needle: &str) -> bool {
    needle.is_empty()
        || key.to_lowercase().contains(needle)
        || table
            .columns
            .iter()
            .any(|column| column.name.to_lowercase().contains(needle))
}

/// The row of column `name` in `table`'s card; the first row when there's
/// no such column.
fn column_index(table: &TableInfo, name: Option<&String>) -> usize {
    name.and_then(|name| table.columns.iter().position(|c| &c.name == name))
        .unwrap_or(0)
}

/// A line for every foreign key between two placed tables in `visible`.
pub fn build_edges(visible: &[(String, &str, &TableInfo)], layout: &DiagramLayout) -> Vec<Edge> {
    let by_key: HashMap<&str, &TableInfo> = visible
        .iter()
        .map(|(key, _, table)| (key.as_str(), *table))
        .collect();
    let mut edges = Vec::new();
    for (key, _, table) in visible {
        let Some(from_card) = layout.position(key) else {
            continue;
        };
        for fk in &table.foreign_keys {
            let to_key = table_key(&fk.ref_schema, &fk.ref_table);
            let (Some(target), Some(to_card)) =
                (by_key.get(to_key.as_str()), layout.position(&to_key))
            else {
                continue;
            };
            edges.push(Edge {
                id: format!("{key}.{}", fk.name),
                from_key: key.clone(),
                to_key,
                key_name: fk.name.clone(),
                from_columns: fk.columns.clone(),
                to_columns: fk.ref_columns.clone(),
                geometry: edge_geometry(
                    from_card,
                    column_index(table, fk.columns.first()),
                    to_card,
                    column_index(target, fk.ref_columns.first()),
                ),
            });
        }
    }
    edges
}

/// The tables a line connects to `focus`.
pub fn neighbours(edges: &[Edge], focus: &str) -> HashSet<String> {
    edges
        .iter()
        .filter_map(|edge| {
            if edge.from_key == focus {
                Some(edge.to_key.clone())
            } else if edge.to_key == focus {
                Some(edge.from_key.clone())
            } else {
                None
            }
        })
        .collect()
}

/// The key columns at both ends of the `lit` edges, by table.
pub fn lit_columns<'a>(lit: impl Iterator<Item = &'a Edge>) -> HashMap<&'a str, HashSet<&'a str>> {
    let mut columns: HashMap<&str, HashSet<&str>> = HashMap::new();
    for edge in lit {
        columns
            .entry(edge.from_key.as_str())
            .or_default()
            .extend(edge.from_columns.iter().map(String::as_str));
        columns
            .entry(edge.to_key.as_str())
            .or_default()
            .extend(edge.to_columns.iter().map(String::as_str));
    }
    columns
}

/// "Many" crow's foot at the referencing end, a bar at the referenced end.
pub fn edge_markers(edge: &EdgeGeometry) -> String {
    let (f, fd) = (edge.from, edge.from_side.sign());
    let (t, td) = (edge.to, edge.to_side.sign());
    let half = MARKER_HALF_HEIGHT;
    format!(
        "M{:.1} {:.1} L{:.1} {:.1} M{:.1} {:.1} L{:.1} {:.1} M{:.1} {:.1} L{:.1} {:.1}",
        fd.mul_add(CROWS_FOOT_LENGTH, f.x),
        f.y,
        f.x,
        f.y - half,
        fd.mul_add(CROWS_FOOT_LENGTH, f.x),
        f.y,
        f.x,
        f.y + half,
        td.mul_add(BAR_INSET, t.x),
        t.y - half,
        td.mul_add(BAR_INSET, t.x),
        t.y + half,
    )
}

/// "just now", "5m ago", "3h ago" or "2d ago".
pub fn age_label(then: u64, now: u64) -> String {
    let seconds = now.saturating_sub(then);
    match seconds {
        0..60 => "just now".to_string(),
        60..3_600 => format!("{}m ago", seconds / 60),
        3_600..86_400 => format!("{}h ago", seconds / 3_600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::{snapshot, table};

    fn shop_edges() -> Vec<Edge> {
        let tables = snapshot(vec![
            table("customers", &["id", "email"], &[]),
            table(
                "orders",
                &["id", "customer_id"],
                &[("customer_id", "customers")],
            ),
            table("tags", &["id"], &[]),
        ]);
        let layout = DiagramLayout::auto(&tables);
        let visible: Vec<_> = tables.keyed_tables().collect();
        build_edges(&visible, &layout)
    }

    #[test]
    fn filter_matches_table_or_column_names() {
        let table = TableInfo {
            name: "orders".to_string(),
            columns: vec![crate::db::schema::ColumnInfo {
                name: "customer_id".to_string(),
                ..Default::default()
            }],
            ..TableInfo::default()
        };
        assert!(matches_filter("public.orders", &table, ""));
        assert!(matches_filter("public.orders", &table, "order"));
        assert!(matches_filter("public.orders", &table, "customer"));
        assert!(!matches_filter("public.orders", &table, "invoice"));
    }

    #[test]
    fn ages_read_naturally() {
        assert_eq!(age_label(100, 130), "just now");
        assert_eq!(age_label(0, 300), "5m ago");
        assert_eq!(age_label(0, 7_300), "2h ago");
        assert_eq!(age_label(0, 200_000), "2d ago");
        assert_eq!(age_label(500, 100), "just now");
    }

    #[test]
    fn every_key_between_placed_tables_is_an_edge() {
        let edges = shop_edges();
        assert_eq!(edges.len(), 1);
        let edge = &edges[0];
        assert_eq!(edge.id, "public.orders.orders_customer_id_fkey");
        assert_eq!(
            (edge.from_key.as_str(), edge.to_key.as_str()),
            ("public.orders", "public.customers")
        );
        assert!(edge.touches("public.orders") && edge.touches("public.customers"));
        assert!(!edge.touches("public.tags"));
    }

    #[test]
    fn keys_to_tables_not_drawn_have_no_edge() {
        let tables = snapshot(vec![table("orders", &["id", "x"], &[("x", "hidden")])]);
        let layout = DiagramLayout::auto(&tables);
        let visible: Vec<_> = tables.keyed_tables().collect();
        assert!(build_edges(&visible, &layout).is_empty());
    }

    #[test]
    fn neighbours_are_the_tables_at_the_other_end() {
        let edges = shop_edges();
        assert_eq!(
            neighbours(&edges, "public.orders"),
            HashSet::from(["public.customers".to_string()])
        );
        assert!(neighbours(&edges, "public.tags").is_empty());
    }

    #[test]
    fn lit_columns_are_the_key_columns_at_both_ends() {
        let edges = shop_edges();
        let lit = lit_columns(edges.iter());
        assert_eq!(lit["public.orders"], HashSet::from(["customer_id"]));
        assert_eq!(lit["public.customers"], HashSet::from(["id"]));
    }

    #[test]
    fn markers_are_drawn_at_both_ends() {
        let edges = shop_edges();
        let markers = edge_markers(&edges[0].geometry);
        assert_eq!(markers.matches('M').count(), 3);
        assert_eq!(markers.matches('L').count(), 3);
    }

    fn highlight<'a>(
        focus: Option<&'a str>,
        selected: &'a [String],
        path: Option<&'a HashSet<&'a str>>,
        neighbours: &'a HashSet<String>,
        matching: &'a HashSet<&'a str>,
    ) -> Highlight<'a> {
        Highlight {
            focus,
            selected,
            path_tables: path,
            neighbours,
            matching,
        }
    }

    #[test]
    fn the_focus_and_its_neighbours_stand_out() {
        let neighbours = HashSet::from(["b".to_string()]);
        let matching = HashSet::new();
        let h = highlight(Some("a"), &[], None, &neighbours, &matching);
        assert_eq!(h.emphasis("a", false), Emphasis::Focus);
        assert_eq!(h.emphasis("b", false), Emphasis::Neighbour);
        assert_eq!(h.emphasis("c", false), Emphasis::Normal);
        assert!(!h.dimmed("a") && !h.dimmed("b"));
        assert!(h.dimmed("c"));
    }

    #[test]
    fn selection_beats_focus_and_is_never_dimmed() {
        let selected = ["a".to_string(), "c".to_string()];
        let neighbours = HashSet::new();
        let matching = HashSet::new();
        let h = highlight(Some("a"), &selected, None, &neighbours, &matching);
        assert_eq!(h.emphasis("a", false), Emphasis::Selected);
        assert_eq!(h.emphasis("c", false), Emphasis::Selected);
        assert!(!h.dimmed("c"));
    }

    #[test]
    fn an_open_notes_panel_focuses_its_card() {
        let neighbours = HashSet::new();
        let matching = HashSet::new();
        let h = highlight(None, &[], None, &neighbours, &matching);
        assert_eq!(h.emphasis("a", true), Emphasis::Focus);
    }

    #[test]
    fn without_a_focus_the_join_path_then_the_filter_decide_dimming() {
        let path = HashSet::from(["a"]);
        let neighbours = HashSet::new();
        let matching = HashSet::from(["b"]);
        let on_path = highlight(None, &[], Some(&path), &neighbours, &matching);
        assert_eq!(on_path.emphasis("a", false), Emphasis::Path);
        assert!(!on_path.dimmed("a"));
        assert!(on_path.dimmed("b"));

        let filtered = highlight(None, &[], None, &neighbours, &matching);
        assert!(!filtered.dimmed("b"));
        assert!(filtered.dimmed("a"));
    }

    #[test]
    fn emphasis_classes_are_distinct() {
        let classes: HashSet<_> = [
            Emphasis::Normal,
            Emphasis::Focus,
            Emphasis::Selected,
            Emphasis::Path,
            Emphasis::Neighbour,
        ]
        .map(Emphasis::card_class)
        .into_iter()
        .collect();
        assert_eq!(classes.len(), 5);
    }
}
