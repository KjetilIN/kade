#[path = "../benches/task/mod.rs"]
mod task;

use task::{BenchmarkTask, ExpectedResult};

const TASK_HEADER: &str = "id: example\nprompt: Count things\nfixture: sample\n";

#[test]
fn parses_the_documented_sql_task() {
    let task: BenchmarkTask =
        serde_saphyr::from_str(include_str!("../benches/tasks/customer-count.yaml"))
            .expect("parse the example task");

    assert_eq!(task.id, "customer-count");
    assert_eq!(task.prompt, "How many customers are there?");
    assert_eq!(task.fixture, "docker/docker-compose.yml");
    assert_eq!(
        task.expected_result,
        ExpectedResult::Sql {
            sql: "SELECT count(*) AS customer_count FROM customers".into(),
        },
    );
    assert!(!task.ordered);
    assert!(task.tolerance.abs() < f64::EPSILON);
    assert_eq!(task.tags, ["easy", "aggregation"]);
}

#[test]
fn parses_inline_rows_and_explicit_scoring_settings() {
    let yaml = format!(
        "{TASK_HEADER}expected_result: {{columns: [total], rows: [[3], [null]]}}\nordered: true\ntolerance: 0.01\n"
    );
    let task: BenchmarkTask = serde_saphyr::from_str(&yaml).expect("parse inline rows");

    assert_eq!(
        task.expected_result,
        ExpectedResult::Rows {
            columns: vec!["total".into()],
            rows: vec![vec![serde_json::json!(3)], vec![serde_json::Value::Null]],
        }
    );
    assert!(task.ordered);
    assert!((task.tolerance - 0.01).abs() < f64::EPSILON);
    assert!(task.tags.is_empty());
}

#[test]
fn rejects_malformed_or_incomplete_tasks() {
    for yaml in [
        "expected_result: [".to_string(),
        TASK_HEADER.to_string(),
        format!("{TASK_HEADER}expected_result: {{columns: [total]}}"),
        format!("{TASK_HEADER}expected_result: {{sql: SELECT 1, columns: [total], rows: [[1]]}}"),
    ] {
        assert!(
            serde_saphyr::from_str::<BenchmarkTask>(&yaml).is_err(),
            "{yaml}"
        );
    }
}
