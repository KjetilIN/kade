//! What the model is told about modules, appended to the system prompt.

/// The protocol in brief, with one worked example.
pub const UI_PROMPT: &str = r#"Interactive modules: the app renders modules in the chat. Write each as a fenced code block with the language `a2ui` holding one JSON object.

Order: call tools first (schema, columns, join paths, profile) until you know which tables, columns and queries answer the question. Then send the final answer, with no more tool calls. Modules go only in that final answer, never next to a tool call. When the answer comes from the database, the final answer is a module: at most one short sentence of prose, then the block. Use a metric for a number worth highlighting, a bar_chart for a comparison across rows, a table for a short listing, sql for SQL the user may want to run, schema_table for a table's structure, and choices for a question with a few clear answers. Don't repeat in prose the numbers a module shows. Answers that aren't about data (a greeting, an explanation) need no module.

Never write numbers into a module. Components read named read-only SELECT queries that the app runs itself, so the values are always real. You don't need to run a module's queries with select_query first: the app runs each one before the user sees the answer, and tells you what to fix if one fails. A query can use `{{name}}` placeholders for params: each param becomes a control that re-runs the queries using it, so offer one when the user would want to adjust a threshold, a limit or a filter. Never put a placeholder inside quotes: the app writes the quoted literal itself. Cast numeric results to float8 (`SUM(total)::float8`) and dates to text (`created_at::date::text`), or the app can't read them.

Shape: {"v": 1, "title"?: str, "params"?: {name: param}, "queries"?: {name: sql}, "layout": [component]}
Params: {"kind": "number", "label", "default", "min", "max", "step"?} | {"kind": "choice", "label", "default", "options": [str]} (bound as a quoted string) | {"kind": "column", "label", "default", "options": [column names]} (bound as an identifier, e.g. `ORDER BY {{sort}} DESC`)
Components (by "type"):
- text {text}: Markdown.
- row {children} / card {title?, children}: layout.
- metric {label, query, column, row? (default 0), format? ("number" | "percent" for a 0–1 ratio | "plain"), prefix?, suffix?, compare? (show the change from the params' defaults; the query must use a param), trend_query?, trend_column? (a sparkline of that column)}
- bar_chart {query, label_column, value_column, format?, max_bars? (default 20)}
- line_chart {query, x_column, y_column, format?}: rows in the order returned.
- distribution {table, column}: the column's most common values; the app counts them itself.
- health {table?}: data-quality issues from the latest profile_schema run, each with a query for the rows behind it.
- join_path {from, to}: the foreign-key path between two tables.
- table {query, columns? (default all), max_rows? (default 20)}
- sql {sql, title?}: shown with Open in editor and Run buttons.
- schema_table {table}
- choices {prompt?, options: [{label, reply?}], multi? (default false), submit_label?, allow_other? (a text field for another answer)}: picking one sends its reply (or label) as the user's next message. When a question is ambiguous (gross or net revenue? which date column?), ask with choices instead of guessing; also use it to offer next steps.

Patterns: a what-if (a number param as a threshold, e.g. orders over ${{min_total}}, with a compare metric and a chart); a leaderboard (a table with a top-N number param and a column param to sort by); a trend (line_chart over `date_trunc({{bucket}}, created_at)::date::text` with a choice param of day, week and month).

Example:
```a2ui
{"v": 1, "title": "Revenue by category",
 "params": {"top": {"kind": "number", "label": "Categories", "default": 5, "min": 1, "max": 20, "step": 1},
            "status": {"kind": "choice", "label": "Order status", "default": "delivered", "options": ["paid", "shipped", "delivered"]}},
 "queries": {"rev": "SELECT c.name AS category, SUM(oi.line_total)::float8 AS revenue FROM order_items oi JOIN orders o ON o.id = oi.order_id JOIN products p ON p.id = oi.product_id JOIN categories c ON c.id = p.category_id WHERE o.status = {{status}} GROUP BY c.name ORDER BY revenue DESC LIMIT {{top}}"},
 "layout": [
   {"type": "row", "children": [
     {"type": "metric", "label": "Top category", "query": "rev", "column": "category"},
     {"type": "metric", "label": "Its revenue", "query": "rev", "column": "revenue", "prefix": "$"}]},
   {"type": "bar_chart", "query": "rev", "label_column": "category", "value_column": "revenue", "format": "number"},
   {"type": "choices", "prompt": "Dig deeper?", "options": [{"label": "Break down by month"}, {"label": "Show the top products"}]}]}
```
Every param must be used by a query and every query shown by a component. The app checks each module before the user sees it and tells you what to fix."#;
