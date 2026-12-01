//! Parsing, checking and binding modules, and the numbers behind them.

#![allow(clippy::unwrap_used)]

use serde_json::json;

use super::chart::bars;
use super::format::format_value;
use super::params::placeholders;
use super::parse::parse_module;
use super::spec::{Format, Metric};
use super::validate::validate;
use super::*;

fn spec(value: serde_json::Value) -> UiSpec {
    serde_json::from_value(value).unwrap()
}

/// A valid module with one number param, one choice param and one query.
fn revenue() -> serde_json::Value {
    json!({
        "v": 1,
        "title": "Revenue",
        "params": {
            "top": {"kind": "number", "label": "Top", "default": 5, "min": 1, "max": 20, "step": 1},
            "status": {"kind": "choice", "label": "Status", "default": "paid", "options": ["paid", "it's"]}
        },
        "queries": {"rev": "SELECT name, total FROM t WHERE s = {{status}} LIMIT {{ top }}"},
        "layout": [
            {"type": "row", "children": [
                {"type": "metric", "label": "Top", "query": "rev", "column": "name"},
                {"type": "metric", "label": "Total", "query": "rev", "column": "total", "format": "number"}
            ]},
            {"type": "bar_chart", "query": "rev", "label_column": "name", "value_column": "total"},
            {"type": "table", "query": "rev", "columns": ["name"]}
        ]
    })
}

fn errors_of(value: serde_json::Value) -> Vec<String> {
    validate(&spec(value))
}

// ---- split / parse ----

#[test]
fn text_without_modules_is_one_markdown_segment() {
    assert_eq!(
        split("Just **text**.\n"),
        vec![Segment::Markdown("Just **text**.\n".into())]
    );
    assert!(split("").is_empty());
}

#[test]
fn modules_are_cut_out_of_the_text_in_order() {
    let text = format!(
        "Before.\n```a2ui\n{}\n```\nBetween.\n```sql\nSELECT 1;\n```\n```A2UI\n{}\n```\n",
        revenue(),
        revenue()
    );
    let segments = split(&text);
    assert_eq!(segments.len(), 4);
    assert_eq!(segments[0], Segment::Markdown("Before.\n".into()));
    assert!(
        matches!(&segments[1], Segment::Module { spec: Ok(spec), .. } if spec.title.as_deref() == Some("Revenue"))
    );
    // Other fences stay Markdown.
    assert!(matches!(&segments[2], Segment::Markdown(text) if text.contains("```sql")));
    assert!(matches!(&segments[3], Segment::Module { spec: Ok(_), .. }));
}

#[test]
fn broken_json_is_a_module_with_an_error_and_its_source() {
    let segments = split("```a2ui\n{\"v\": 1,\n```\n");
    let [Segment::Module {
        source,
        spec: Err(errors),
    }] = segments.as_slice()
    else {
        panic!("expected one broken module, got {segments:?}");
    };
    assert_eq!(source, "{\"v\": 1,\n");
    assert!(errors[0].contains("JSON"));
}

#[test]
fn an_unclosed_block_runs_to_the_end() {
    let segments = split(&format!("Hi.\n```a2ui\n{}", revenue()));
    assert!(matches!(
        segments.last(),
        Some(Segment::Module { spec: Ok(_), .. })
    ));
}

#[test]
fn an_unknown_component_type_is_reported() {
    let errors = parse_module(r#"{"v": 1, "layout": [{"type": "pie"}]}"#).unwrap_err();
    assert!(errors[0].contains("pie"), "{errors:?}");
}

#[test]
fn params_and_queries_keep_the_order_they_were_written_in() {
    let module = spec(revenue());
    let names: Vec<_> = module
        .params
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(names, ["top", "status"]);
}

// ---- validate ----

#[test]
fn a_well_formed_module_has_no_errors() {
    assert_eq!(errors_of(revenue()), Vec::<String>::new());
}

#[test]
fn the_version_and_an_empty_layout_are_checked() {
    let errors = errors_of(json!({"v": 2, "layout": []}));
    assert!(errors.iter().any(|error| error.contains("`v` is 2")));
    assert!(errors
        .iter()
        .any(|error| error.contains("`layout` is empty")));
}

#[test]
fn components_must_read_queries_that_exist() {
    let errors = errors_of(json!({
        "v": 1,
        "layout": [{"type": "metric", "label": "x", "query": "nope", "column": "c"}]
    }));
    assert_eq!(
        errors,
        ["A component reads query `nope`, which isn't in `queries`."]
    );
}

#[test]
fn placeholders_must_be_declared_and_params_used() {
    let errors = errors_of(json!({
        "v": 1,
        "params": {"unused": {"kind": "number", "label": "u", "default": 1, "min": 0, "max": 2}},
        "queries": {"q": "SELECT {{missing}}"},
        "layout": [{"type": "table", "query": "q"}]
    }));
    assert!(errors.iter().any(|error| error.contains("`{{missing}}`")));
    assert!(errors
        .iter()
        .any(|error| error.contains("Param `unused` isn't used")));
}

#[test]
fn queries_no_component_shows_are_reported() {
    let errors = errors_of(json!({
        "v": 1,
        "queries": {"q": "SELECT 1"},
        "layout": [{"type": "text", "text": "hi"}]
    }));
    assert_eq!(errors, ["Query `q` isn't shown by any component; drop it."]);
}

#[test]
fn param_ranges_and_options_are_checked() {
    let errors = errors_of(json!({
        "v": 1,
        "params": {
            "n": {"kind": "number", "label": "n", "default": 50, "min": 0, "max": 10, "step": 0},
            "flipped": {"kind": "number", "label": "f", "default": 1, "min": 5, "max": 1},
            "c": {"kind": "choice", "label": "c", "default": "x", "options": ["a"]},
            "Bad-Name": {"kind": "choice", "label": "b", "default": "a", "options": ["a"]}
        },
        "queries": {"q": "SELECT {{n}}, {{flipped}}, {{c}}, {{Bad-Name}}"},
        "layout": [{"type": "table", "query": "q"}]
    }));
    assert!(errors
        .iter()
        .any(|error| error.contains("`default` 50 is outside")));
    assert!(errors
        .iter()
        .any(|error| error.contains("`step` must be above 0")));
    assert!(errors
        .iter()
        .any(|error| error.contains("`min` must be below `max`")));
    assert!(errors
        .iter()
        .any(|error| error.contains("\"x\" isn't one of its options")));
    assert!(errors.iter().any(|error| error.contains("lowercase name")));
}

#[test]
fn size_and_nesting_are_limited() {
    let text = json!({"type": "text", "text": "x"});
    let many: Vec<_> = (0..41).map(|_| text.clone()).collect();
    assert!(errors_of(json!({"v": 1, "layout": many}))
        .iter()
        .any(|error| error.contains("at most 40 components")));

    let mut nested = text;
    for _ in 0..4 {
        nested = json!({"type": "card", "children": [nested]});
    }
    assert!(errors_of(json!({"v": 1, "layout": [nested]}))
        .iter()
        .any(|error| error.contains("at most 4 deep")));
}

#[test]
fn leaf_components_are_checked() {
    let errors = errors_of(json!({
        "v": 1,
        "queries": {"q": "SELECT 1"},
        "layout": [
            {"type": "row", "children": []},
            {"type": "sql", "sql": "SELECT {{x}}"},
            {"type": "schema_table", "table": " "},
            {"type": "table", "query": "q", "max_rows": 500},
            {"type": "bar_chart", "query": "q", "label_column": "a", "value_column": "b", "max_bars": 0},
            {"type": "choices", "options": []}
        ]
    }));
    assert_eq!(errors.len(), 6, "{errors:?}");
}

fn named(columns: &[&str]) -> ColumnUse {
    ColumnUse {
        all: false,
        columns: columns.iter().map(|column| (*column).to_string()).collect(),
    }
}

#[test]
fn referenced_columns_are_collected_per_query() {
    assert_eq!(
        referenced_columns(&spec(revenue())),
        [("rev".to_string(), named(&["name", "total"]))]
    );
}

#[test]
fn a_table_without_a_projection_reads_every_column() {
    let module = spec(json!({
        "v": 1,
        "queries": {"q": "SELECT * FROM products"},
        "layout": [
            {"type": "table", "query": "q"},
            {"type": "metric", "label": "x", "query": "q", "column": "price"}
        ]
    }));
    assert_eq!(
        referenced_columns(&module),
        [(
            "q".to_string(),
            ColumnUse {
                all: true,
                columns: vec!["price".to_string()]
            }
        )]
    );
}

#[test]
fn schema_refs_are_found_inside_layouts() {
    let module = spec(json!({
        "v": 1,
        "layout": [{"type": "card", "children": [
            {"type": "schema_table", "table": "orders"},
            {"type": "distribution", "table": "orders", "column": "status"},
            {"type": "join_path", "from": "order_items", "to": "customers"},
            {"type": "health"},
            {"type": "health", "table": "products"}
        ]}]
    }));
    assert_eq!(
        schema_refs(&module),
        [
            SchemaRef::Table("orders".into()),
            SchemaRef::Column {
                table: "orders".into(),
                column: "status".into()
            },
            SchemaRef::Path {
                from: "order_items".into(),
                to: "customers".into()
            },
            SchemaRef::Table("products".into()),
        ]
    );
}

// ---- params ----

#[test]
fn placeholders_are_listed_trimmed() {
    assert_eq!(placeholders("a {{x}} b {{ y }} c {{z"), ["x", "y"]);
}

#[test]
fn defaults_bind_as_literals() {
    let module = spec(revenue());
    let sql = module.query("rev").unwrap();
    assert_eq!(
        bind(&module, sql, &defaults(&module)).unwrap(),
        "SELECT name, total FROM t WHERE s = 'paid' LIMIT 5"
    );
}

#[test]
fn numbers_are_clamped_and_snapped_to_the_step() {
    let module = spec(revenue());
    let sql = "{{top}}";
    let with = |value: f64| {
        let mut values = defaults(&module);
        values.insert("top".into(), ParamValue::Number(value));
        bind(&module, sql, &values).unwrap()
    };
    assert_eq!(with(7.4), "7");
    assert_eq!(with(99.0), "20");
    assert_eq!(with(-3.0), "1");
    assert_eq!(with(f64::NAN), "5");
}

#[test]
fn decimal_and_negative_numbers_bind_safely() {
    let module = spec(json!({
        "v": 1,
        "params": {"x": {"kind": "number", "label": "x", "default": -2.5, "min": -10, "max": 10, "step": 0.5}},
        "queries": {"q": "SELECT 1 -{{x}}"},
        "layout": [{"type": "table", "query": "q"}]
    }));
    // Parenthesised, so `-` followed by `-2.5` can't become a comment.
    assert_eq!(
        bind(&module, "SELECT 1 -{{x}}", &defaults(&module)).unwrap(),
        "SELECT 1 -(-2.5)"
    );
}

#[test]
fn choices_bind_only_declared_options_with_quotes_escaped() {
    let module = spec(revenue());
    let mut values = defaults(&module);
    values.insert("status".into(), ParamValue::Choice("it's".into()));
    assert_eq!(bind(&module, "{{status}}", &values).unwrap(), "'it''s'");

    values.insert(
        "status".into(),
        ParamValue::Choice("'; DROP TABLE t; --".into()),
    );
    assert_eq!(bind(&module, "{{status}}", &values).unwrap(), "'paid'");
}

#[test]
fn an_undeclared_placeholder_fails_to_bind() {
    let module = spec(revenue());
    assert_eq!(
        bind(&module, "SELECT {{nope}}", &defaults(&module)),
        Err("`{{nope}}` isn't one of the module's params.".into())
    );
}

#[test]
fn slider_steps_default_to_a_hundredth_of_the_range() {
    let module = spec(json!({
        "v": 1,
        "params": {
            "a": {"kind": "number", "label": "a", "default": 0, "min": 0, "max": 200},
            "b": {"kind": "number", "label": "b", "default": 0, "min": 0, "max": 1, "step": 0.25}
        },
        "queries": {"q": "SELECT {{a}}, {{b}}"},
        "layout": [{"type": "table", "query": "q"}]
    }));
    assert!((slider_step(module.param("a").unwrap()) - 2.0).abs() < f64::EPSILON);
    assert!((slider_step(module.param("b").unwrap()) - 0.25).abs() < f64::EPSILON);
}

// ---- format ----

#[test]
fn numbers_get_thousands_separators_and_at_most_two_decimals() {
    assert_eq!(
        format_value("1234567.891", Some(1_234_567.891), None, None, None),
        "1,234,567.89"
    );
    assert_eq!(
        format_value("1000", Some(1000.0), Some(Format::Number), Some("$"), None),
        "$1,000"
    );
    assert_eq!(
        format_value("-1234.5", Some(-1234.5), None, None, None),
        "-1,234.5"
    );
    assert_eq!(
        format_value("12", Some(12.0), None, None, Some(" orders")),
        "12 orders"
    );
}

#[test]
fn percent_and_plain_formats() {
    assert_eq!(
        format_value("0.4567", Some(0.4567), Some(Format::Percent), None, None),
        "45.7%"
    );
    assert_eq!(
        format_value("1234", Some(1234.0), Some(Format::Plain), None, None),
        "1234"
    );
    assert_eq!(
        format_value("Books", None, Some(Format::Number), None, None),
        "Books"
    );
}

// ---- chart ----

#[test]
fn bars_are_sized_against_the_largest_value() {
    let rows = vec![
        ("a".to_string(), Some(50.0), "50".to_string()),
        ("b".to_string(), Some(-100.0), "-100".to_string()),
        ("c".to_string(), None, "NULL".to_string()),
        ("d".to_string(), Some(1.0), "1".to_string()),
    ];
    let bars = bars(&rows, 3);
    assert_eq!(bars.len(), 3);
    assert!((bars[0].fraction - 0.5).abs() < f64::EPSILON);
    assert!(bars[1].negative && (bars[1].fraction - 1.0).abs() < f64::EPSILON);
    assert!(bars[2].fraction.abs() < f64::EPSILON && !bars[2].negative);
}

#[test]
fn all_zero_bars_have_no_length() {
    let rows = vec![("a".to_string(), Some(0.0), "0".to_string())];
    assert!(bars(&rows, 5)[0].fraction.abs() < f64::EPSILON);
}

// ---- feedback / prompt ----

#[test]
fn feedback_lists_every_error() {
    let text = feedback(&["one".into(), "two".into()]);
    assert!(text.contains("- one\n- two"));
    assert!(text.contains("```a2ui"));
}

#[test]
fn the_prompt_example_is_a_valid_module() {
    let segments = split(UI_PROMPT);
    let modules: Vec<_> = segments
        .iter()
        .filter_map(|segment| match segment {
            Segment::Module { spec, .. } => Some(spec),
            Segment::Markdown(_) => None,
        })
        .collect();
    assert_eq!(modules.len(), 1);
    assert!(modules[0].is_ok(), "{:?}", modules[0]);
}

// ---- data ----

fn rows() -> (Vec<String>, Vec<Vec<crate::db::result::TableCell>>) {
    use crate::db::result::TableCell;
    (
        vec!["name".into(), "total".into()],
        vec![
            vec![TableCell::text("Books"), TableCell::float(1234.5)],
            vec![TableCell::text("Games"), TableCell::integer(600)],
            vec![TableCell::text("Toys"), TableCell::null()],
        ],
    )
}

fn component(value: serde_json::Value) -> Component {
    serde_json::from_value(value).unwrap()
}

#[test]
fn metrics_read_one_cell_and_format_it() {
    let (columns, cells) = rows();
    let Component::Metric(metric) = component(json!({
        "type": "metric", "label": "x", "query": "q", "column": "total", "row": 1, "prefix": "$"
    })) else {
        unreachable!()
    };
    assert_eq!(metric_value(&columns, &cells, &metric), Ok("$600".into()));

    let Component::Metric(missing) = component(json!({
        "type": "metric", "label": "x", "query": "q", "column": "nope"
    })) else {
        unreachable!()
    };
    assert_eq!(
        metric_value(&columns, &cells, &missing),
        Err("The query has no column `nope`.".into())
    );
    let Component::Metric(past_end) = component(json!({
        "type": "metric", "label": "x", "query": "q", "column": "name", "row": 9
    })) else {
        unreachable!()
    };
    assert_eq!(
        metric_value(&columns, &cells, &past_end),
        Err("The query returned no row 10.".into())
    );
}

#[test]
fn charts_get_one_bar_per_row() {
    let (columns, cells) = rows();
    let Component::BarChart(chart) = component(json!({
        "type": "bar_chart", "query": "q", "label_column": "name", "value_column": "total"
    })) else {
        unreachable!()
    };
    let bars = chart_bars(&columns, &cells, &chart).unwrap();
    assert_eq!(bars.len(), 3);
    assert_eq!(bars[0].label, "Books");
    assert_eq!(bars[0].value, "1,234.5");
    assert!((bars[0].fraction - 1.0).abs() < f64::EPSILON);
    assert_eq!(bars[2].value, "NULL");
}

#[test]
fn tables_pick_columns_and_cap_rows() {
    let (columns, cells) = rows();
    let Component::Table(table) = component(json!({
        "type": "table", "query": "q", "columns": ["total"], "max_rows": 2
    })) else {
        unreachable!()
    };
    assert_eq!(
        table_data(&columns, &cells, &table),
        Ok(TableData {
            columns: vec!["total".into()],
            rows: vec![vec!["1234.5".into()], vec!["600".into()]],
            hidden: 1,
        })
    );
}

// ---- phase 2: params, components, data ----

#[test]
fn column_params_bind_as_identifiers_from_their_options() {
    let module = spec(json!({
        "v": 1,
        "params": {"sort": {"kind": "column", "label": "Sort", "default": "revenue", "options": ["revenue", "Order Count"]}},
        "queries": {"q": "SELECT * FROM t ORDER BY {{sort}} DESC"},
        "layout": [{"type": "table", "query": "q"}]
    }));
    assert_eq!(validate(&module), Vec::<String>::new());
    let mut values = defaults(&module);
    assert_eq!(bind(&module, "{{sort}}", &values).unwrap(), "revenue");
    values.insert("sort".into(), ParamValue::Choice("Order Count".into()));
    assert_eq!(
        bind(&module, "{{sort}}", &values).unwrap(),
        "\"Order Count\""
    );
    values.insert("sort".into(), ParamValue::Choice("1; DROP TABLE t".into()));
    assert_eq!(bind(&module, "{{sort}}", &values).unwrap(), "revenue");
}

#[test]
fn binding_rejects_wrong_types_and_escapes_declared_column_names() {
    let module = spec(json!({
        "v": 1,
        "params": {
            "n": {"kind": "number", "label": "n", "default": 2, "min": 0, "max": 10},
            "c": {"kind": "choice", "label": "c", "default": "safe", "options": ["safe"]},
            "col": {"kind": "column", "label": "col", "default": "id", "options": ["id", "a\"; DROP TABLE t; --"]}
        },
        "queries": {"q": "SELECT {{col}} FROM t WHERE status = {{c}} LIMIT {{n}}"},
        "layout": [{"type": "table", "query": "q"}]
    }));
    assert!(validate(&module).is_empty());
    let sql = module.query("q").unwrap();
    let mut values = defaults(&module);
    values.insert("n".into(), ParamValue::Choice("0; DROP TABLE t".into()));
    values.insert("c".into(), ParamValue::Number(1.0));
    values.insert(
        "col".into(),
        ParamValue::Choice("a\"; DROP TABLE t; --".into()),
    );
    assert_eq!(
        bind(&module, sql, &values).unwrap(),
        "SELECT \"a\"\"; DROP TABLE t; --\" FROM t WHERE status = 'safe' LIMIT 2"
    );

    for number in [f64::INFINITY, f64::NEG_INFINITY] {
        values.insert("n".into(), ParamValue::Number(number));
        assert!(bind(&module, sql, &values).unwrap().ends_with("LIMIT 2"));
    }
}

#[test]
fn compare_needs_a_param_and_trends_need_both_fields() {
    let errors = errors_of(json!({
        "v": 1,
        "queries": {"q": "SELECT 1 AS n"},
        "layout": [
            {"type": "metric", "label": "A", "query": "q", "column": "n", "compare": true},
            {"type": "metric", "label": "B", "query": "q", "column": "n", "trend_query": "q"}
        ]
    }));
    assert!(errors
        .iter()
        .any(|error| error.contains("Metric `A` compares")));
    assert!(errors
        .iter()
        .any(|error| error.contains("Metric `B`: give both")));
}

#[test]
fn a_trend_query_counts_as_shown_and_its_column_as_read() {
    let module = spec(json!({
        "v": 1,
        "queries": {"now": "SELECT 1 AS n", "trend": "SELECT 1 AS d"},
        "layout": [{"type": "metric", "label": "A", "query": "now", "column": "n", "trend_query": "trend", "trend_column": "d"}]
    }));
    assert_eq!(validate(&module), Vec::<String>::new());
    assert_eq!(
        referenced_columns(&module),
        [
            ("now".to_string(), named(&["n"])),
            ("trend".to_string(), named(&["d"]))
        ]
    );
}

#[test]
fn distributions_imply_a_query_once_their_table_resolves() {
    use crate::db::schema::test_support::{snapshot, table};
    let schema = snapshot(vec![
        table("sales.2026", &["id", "status"], &[]),
        table("Order Items", &["id", "status"], &[]),
    ]);
    let module = spec(json!({
        "v": 1,
        "layout": [
            {"type": "distribution", "table": "sales.2026", "column": "status"},
            {"type": "distribution", "table": "public.Order Items", "column": "status"},
            {"type": "distribution", "table": "nope", "column": "status"}
        ]
    }));
    assert_eq!(validate(&module), Vec::<String>::new());
    // Without a schema nothing can be resolved, so nothing is implied.
    assert!(module.all_queries(None).is_empty());

    let queries = module.all_queries(Some(&schema));
    assert_eq!(queries.len(), 2);
    assert_eq!(
        queries[0].0,
        distribution_query_name("sales.2026", "status")
    );
    // The dot stays inside the table's name.
    assert!(
        queries[0].1.contains("FROM \"sales.2026\" GROUP BY 1"),
        "{}",
        queries[0].1
    );
    assert!(queries[1].1.contains("FROM \"Order Items\" GROUP BY 1"));
    assert!(queries[0].1.starts_with("SELECT status::text AS value"));
}

#[test]
fn the_query_limit_counts_distinct_distributions() {
    let distributions: Vec<_> = (0..9)
        .map(|index| json!({"type": "distribution", "table": "t", "column": format!("c{index}")}))
        .chain(std::iter::once(
            json!({"type": "distribution", "table": "t", "column": "c0"}),
        ))
        .collect();
    let errors = errors_of(json!({"v": 1, "layout": distributions}));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("at most 8 queries")),
        "{errors:?}"
    );

    let eight: Vec<_> = (0..8)
        .map(|index| json!({"type": "distribution", "table": "t", "column": format!("c{index}")}))
        .collect();
    assert_eq!(
        errors_of(json!({"v": 1, "layout": eight})),
        Vec::<String>::new()
    );
}

// ---- review fixes: fences, precision, formats ----

#[test]
fn a2ui_blocks_inside_other_code_blocks_stay_markdown() {
    let module = r#"{"v": 1, "layout": [{"type": "text", "text": "hi"}]}"#;
    for text in [
        format!("Example:\n````\n```a2ui\n{module}\n```\n````\nDone.\n"),
        format!("Example:\n~~~\n```a2ui\n{module}\n```\n~~~\n"),
        "```json\n```a2ui\n```\n".to_string(),
    ] {
        let segments = split(&text);
        assert!(
            segments
                .iter()
                .all(|segment| matches!(segment, Segment::Markdown(_))),
            "{text:?} gave {segments:?}"
        );
    }
}

#[test]
fn a_module_fence_closes_on_a_matching_or_longer_fence() {
    let module = r#"{"v": 1, "layout": [{"type": "text", "text": "x"}]}"#;
    // A shorter or different fence inside doesn't close it.
    let text = format!("````a2ui\n{module}\n```\n~~~~\n`````\nafter\n");
    let segments = split(&text);
    assert!(matches!(&segments[0], Segment::Module { source, .. } if source.contains("~~~~")));
    assert_eq!(segments[1], Segment::Markdown("after\n".into()));

    let indented = format!("    ```a2ui\n{module}\n    ```\n");
    assert!(matches!(
        split(&indented).as_slice(),
        [Segment::Markdown(_)]
    ));
}

#[test]
fn snapped_values_keep_their_precision() {
    let module = |step: f64, min: f64, default: f64| {
        spec(json!({
            "v": 1,
            "params": {"x": {"kind": "number", "label": "x", "default": default, "min": min, "max": 1, "step": step}},
            "queries": {"q": "SELECT {{x}}"},
            "layout": [{"type": "table", "query": "q"}]
        }))
    };
    let tiny = module(1e-10, 0.0, 1e-10);
    assert_eq!(
        bind(&tiny, "{{x}}", &defaults(&tiny)).unwrap(),
        "0.0000000001"
    );
    let tenths = module(0.1, 0.0, 0.0);
    let mut values = defaults(&tenths);
    values.insert("x".into(), ParamValue::Number(0.31));
    assert_eq!(bind(&tenths, "{{x}}", &values).unwrap(), "0.3");
}

#[test]
fn plain_line_labels_use_the_cells_own_text() {
    use crate::db::result::TableCell;
    let columns = vec!["day".to_string(), "n".to_string()];
    let cells = vec![
        vec![TableCell::text("a"), TableCell::text("0012.50")],
        vec![TableCell::text("b"), TableCell::text("3")],
    ];
    let Component::LineChart(chart) = component(json!({
        "type": "line_chart", "query": "q", "x_column": "day", "y_column": "n", "format": "plain"
    })) else {
        unreachable!()
    };
    let data = line_data(&columns, &cells, &chart).unwrap();
    assert_eq!((data.low.as_str(), data.high.as_str()), ("3", "0012.50"));
}

#[test]
fn plain_deltas_show_the_number_itself() {
    use crate::db::result::TableCell;
    let columns = vec!["n".to_string()];
    let metric = metric_of(json!({
        "type": "metric", "label": "x", "query": "q", "column": "n", "format": "plain"
    }));
    assert_eq!(
        metric_delta(
            (&columns, &[vec![TableCell::integer(1_250)]]),
            (&columns, &[vec![TableCell::integer(1_000)]]),
            &metric
        ),
        Some("+250 vs default".into())
    );
}

#[test]
fn empty_results_with_columns_show_no_rows_instead_of_a_column_error() {
    let columns = vec!["category".to_string(), "n".to_string()];
    let Component::BarChart(chart) = component(json!({
        "type": "bar_chart", "query": "q", "label_column": "category", "value_column": "n"
    })) else {
        unreachable!()
    };
    assert_eq!(chart_bars(&columns, &[], &chart), Ok(Vec::new()));
    let Component::Table(table) = component(json!({
        "type": "table", "query": "q", "columns": ["n"]
    })) else {
        unreachable!()
    };
    assert_eq!(table_data(&columns, &[], &table).unwrap().rows.len(), 0);
}

#[test]
fn join_paths_need_two_different_tables() {
    let errors = errors_of(json!({
        "v": 1,
        "layout": [
            {"type": "join_path", "from": "orders", "to": "orders"},
            {"type": "join_path", "from": "", "to": "orders"}
        ]
    }));
    assert_eq!(errors.len(), 2, "{errors:?}");
}

#[test]
fn line_points_fill_the_box_with_the_largest_value_on_top() {
    let points = line_points(&[1.0, 3.0, 2.0], 100.0, 10.0);
    assert_eq!(points, [(0.0, 10.0), (50.0, 0.0), (100.0, 5.0)]);
    assert_eq!(
        line_points(&[4.0, 4.0], 10.0, 10.0),
        [(0.0, 5.0), (10.0, 5.0)]
    );
    assert_eq!(line_points(&[7.0], 10.0, 10.0), [(5.0, 5.0)]);
    assert_eq!(svg_points(&[(0.0, 1.5), (2.0, 3.0)]), "0.00,1.50 2.00,3.00");
}

fn metric_of(value: serde_json::Value) -> Metric {
    let Component::Metric(metric) = component(value) else {
        unreachable!()
    };
    metric
}

#[test]
fn metric_deltas_compare_against_the_defaults() {
    use crate::db::result::TableCell;
    let columns = vec!["n".to_string()];
    let now = vec![vec![TableCell::integer(1_250)]];
    let before = vec![vec![TableCell::integer(1_000)]];
    let metric = metric_of(json!({"type": "metric", "label": "x", "query": "q", "column": "n"}));
    assert_eq!(
        metric_delta((&columns, &now), (&columns, &before), &metric),
        Some("+250 vs default".into())
    );
    assert_eq!(
        metric_delta((&columns, &before), (&columns, &now), &metric),
        Some("−250 vs default".into())
    );
    assert_eq!(
        metric_delta((&columns, &now), (&columns, &now), &metric),
        None
    );
}

#[test]
fn line_data_labels_the_ends_and_the_range() {
    use crate::db::result::TableCell;
    let (columns, cells) = (
        vec!["day".to_string(), "orders".to_string()],
        vec![
            vec![TableCell::text("2026-01-01"), TableCell::integer(5)],
            vec![TableCell::text("2026-01-02"), TableCell::null()],
            vec![TableCell::text("2026-01-03"), TableCell::integer(1_500)],
        ],
    );
    let Component::LineChart(chart) = component(json!({
        "type": "line_chart", "query": "q", "x_column": "day", "y_column": "orders"
    })) else {
        unreachable!()
    };
    let data = line_data(&columns, &cells, &chart).unwrap();
    assert_eq!(data.values, [5.0, 1500.0]);
    assert_eq!(
        (data.first.as_str(), data.last.as_str()),
        ("2026-01-01", "2026-01-03")
    );
    assert_eq!((data.low.as_str(), data.high.as_str()), ("5", "1,500"));
    assert_eq!(
        column_numbers(&columns, &cells, "orders").unwrap(),
        [5.0, 1500.0]
    );
}

#[test]
fn distribution_data_summarises_the_counts() {
    use crate::db::result::TableCell;
    let columns: Vec<String> = ["value", "count", "distinct_values", "total"]
        .map(String::from)
        .to_vec();
    let row = |value: &str, count: i64| {
        vec![
            TableCell::text(value),
            TableCell::integer(count),
            TableCell::integer(3),
            TableCell::integer(1_200),
        ]
    };
    let data = distribution_data(&columns, &[row("paid", 900), row("shipped", 300)]).unwrap();
    assert_eq!(data.bars.len(), 2);
    assert_eq!(data.summary, "2 of 3 distinct values · 1,200 rows");
    assert_eq!(
        distribution_data(&columns, &[]).unwrap().summary,
        "No rows."
    );
}

#[test]
fn health_rows_put_broken_data_first_with_a_query_for_it() {
    use crate::db::profile::{HealthIssue, HealthKind, Profile};
    let shop = crate::db::schema::test_support::shop();
    let issue = |table: &str, column: &str, kind| HealthIssue {
        table: table.into(),
        column: Some(column.into()),
        kind,
    };
    let profile = Profile {
        health: vec![
            issue(
                "public.customers",
                "email",
                HealthKind::MostlyNull { percent: 80 },
            ),
            issue(
                "public.orders",
                "customer_id",
                HealthKind::Orphans { count: 2 },
            ),
        ],
        ..Profile::default()
    };

    let report = health_report(&profile, None, &shop).unwrap();
    let rows = &report.rows;
    assert!(rows[0].serious && rows[0].text.contains("orders.customer_id"));
    assert_eq!(
        rows[0].fix_sql.as_deref(),
        Some(
            "SELECT c.* FROM orders c LEFT JOIN customers p ON p.id = c.customer_id \
             WHERE c.customer_id IS NOT NULL AND p.id IS NULL LIMIT 100"
        )
    );
    assert_eq!(
        rows[1].fix_sql.as_deref(),
        Some("SELECT * FROM customers WHERE email IS NULL LIMIT 100")
    );

    let customers = health_report(&profile, Some("customers"), &shop).unwrap();
    assert_eq!(customers.rows.len(), 1);
    assert!(health_report(&profile, Some("nope"), &shop).is_err());
}

fn stats(table: &str, sampled: bool) -> serde_json::Value {
    json!({"table": table, "rows": 10, "sampled": sampled, "ranges": []})
}

#[test]
fn health_is_clean_only_when_the_whole_scope_was_checked() {
    use crate::db::profile::Profile;
    let shop = crate::db::schema::test_support::shop();
    let profile: Profile = serde_json::from_value(json!({
        "tables": [stats("public.orders", false), stats("public.products", true)],
        "skipped": ["public.customers", "public.orders.orders_customer_id_fkey"]
    }))
    .unwrap();

    // Checked, but one of its keys' checks failed.
    let orders = health_report(&profile, Some("orders"), &shop).unwrap();
    assert!(!orders.clean);
    assert_eq!(
        orders.notes,
        ["1 check couldn't run: public.orders.orders_customer_id_fkey."]
    );

    // Its own check failed, so it was never profiled.
    let customers = health_report(&profile, Some("customers"), &shop).unwrap();
    assert!(!customers.clean);
    assert!(customers.notes[0].contains("public.customers wasn't profiled"));

    let products = health_report(&profile, Some("products"), &shop).unwrap();
    assert!(products.clean);
    assert_eq!(
        products.notes,
        ["public.products was checked on a sample of its rows."]
    );

    let all = health_report(&profile, None, &shop).unwrap();
    assert!(!all.clean);
    assert!(all.notes[0].starts_with("2 checks couldn't run"));
    assert_eq!(all.notes[1], "1 table was checked on a sample of its rows.");

    let fully: Profile =
        serde_json::from_value(json!({"tables": [stats("public.orders", false)]})).unwrap();
    assert!(health_report(&fully, None, &shop).unwrap().clean);
    assert!(
        !health_report(&Profile::default(), None, &shop)
            .unwrap()
            .clean
    );
}

#[test]
fn join_views_list_the_tables_and_hops() {
    let shop = crate::db::schema::test_support::shop();
    let view = join_view(&shop, "order_items", "customers").unwrap();
    assert_eq!(
        view.tables,
        ["public.order_items", "public.orders", "public.customers"]
    );
    assert_eq!(view.hops.len(), 2);
    assert!(join_view(&shop, "tags", "orders").is_err());
}
