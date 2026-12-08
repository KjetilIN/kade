# Benchmark task format

Use one YAML file per task and name it after its `id`, as in
[customer-count.yaml](customer-count.yaml).

| Field | Meaning |
| --- | --- |
| `id` | Task identifier matching the filename stem |
| `prompt` | Natural-language question sent to the agent |
| `fixture` | Path or reference identifying the database fixture |
| `expected_result` | Either a gold `sql` query, or `columns` (a list of names) and `rows` (a list of arrays in column order) |
| `ordered` | Whether row order matters for scoring. Defaults to `false` |
| `tolerance` | Absolute epsilon for floating-point comparisons. Defaults to `0.0` |
| `tags` | Difficulty and category labels. Defaults to an empty list |

For an inline result, `expected_result: { columns: [total], rows: [[3]] }`
describes one row with the value 3 in the total column.
