//! Layout, groups, edges and persistence of the diagram.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use super::geometry::{column_anchor_y, Side};
use super::*;
use crate::db::schema::{
    table_key, ColumnInfo, ForeignKeyInfo, SchemaInfo, SchemaSnapshot, TableInfo,
};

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
    let boxes: Vec<(Point, f64)> = snapshot
        .keyed_tables()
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
    assert_eq!(edge.from_side, Side::Left);
    assert_eq!(edge.to.x, CARD_WIDTH);
    assert_eq!(edge.to_side, Side::Right);
    assert_eq!(edge.from.y, column_anchor_y(right, 2));
    assert_eq!(edge.to.y, CARD_BORDER + HEADER_HEIGHT + ROW_HEIGHT / 2.0);
    assert!(edge.path.starts_with("M400.0 "));
}

#[test]
fn overlapping_cards_and_self_references_loop_out_the_right_side() {
    let card = Point { x: 0.0, y: 0.0 };
    let edge = edge_geometry(card, 3, card, 0);
    assert_eq!((edge.from_side, edge.to_side), (Side::Right, Side::Right));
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
    for (key, _, _) in shop().keyed_tables() {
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

#[test]
fn an_empty_layout_has_no_bounds() {
    assert_eq!(DiagramLayout::default().bounds(&shop()), None);
    assert_eq!(
        DiagramLayout::auto(&shop()).bounds(&SchemaSnapshot::default()),
        None
    );
}

#[test]
fn moving_into_an_existing_group_appends_to_it() {
    let mut layout = DiagramLayout::default();
    layout.move_to_group(&["public.a".to_string()], "Sales");
    layout.move_to_group(&["public.b".to_string()], "Sales");
    assert_eq!(layout.groups.len(), 1);
    assert_eq!(layout.groups[0].tables, ["public.a", "public.b"]);
    assert_eq!(layout.group_of("public.b"), Some("Sales"));
    assert_eq!(layout.group_of("public.c"), None);
}

#[test]
fn sides_point_along_x() {
    assert_eq!(Side::Left.sign(), -1.0);
    assert_eq!(Side::Right.sign(), 1.0);
}

#[test]
fn card_heights_grow_by_one_row_per_column() {
    assert_eq!(card_height(1) - card_height(0), ROW_HEIGHT);
    assert!(card_height(0) > HEADER_HEIGHT);
}

#[test]
fn removing_tables_from_groups_drops_emptied_groups() {
    let mut layout = DiagramLayout::default();
    layout.move_to_group(&["public.a".to_string()], "Solo");
    layout.move_to_group(&["public.b".to_string(), "public.c".to_string()], "Pair");
    layout.remove_from_groups(&["public.a".to_string(), "public.b".to_string()]);
    assert_eq!(layout.groups.len(), 1);
    assert_eq!(layout.groups[0].name, "Pair");
    assert_eq!(layout.groups[0].tables, ["public.c"]);
}
