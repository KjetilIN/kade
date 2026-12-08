use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub struct BenchmarkTask {
    pub id: String,
    pub prompt: String,
    pub fixture: String,
    pub expected_result: ExpectedResult,
    #[serde(default)]
    pub ordered: bool,
    #[serde(default)]
    pub tolerance: f64,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged, deny_unknown_fields)]
pub enum ExpectedResult {
    Sql {
        sql: String,
    },
    Rows {
        columns: Vec<String>,
        rows: Vec<Vec<Value>>,
    },
}
