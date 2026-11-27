# a2ui: interactive modules in agent answers

The agent can answer with **modules** as well as Markdown: metrics, bar charts, tables, SQL cards, schema cards and quick replies, with sliders and chips that re-run the data behind them. A module is a fenced code block with the language `a2ui` holding one JSON document:

````
Revenue is concentrated in a few categories.
```a2ui
{"v": 1, "title": "Revenue by category", "params": {...}, "queries": {...}, "layout": [...]}
```
````

The protocol is inspired by Google's [A2UI](https://a2ui.org), but kade doesn't speak A2UI on the wire:

| Idea | From A2UI | kade |
|---|---|---|
| Declarative catalog | The model picks components from a catalog and never writes markup | Same; the catalog is below |
| Data model | Components bind to data, not literals | Components read **named read-only queries the app runs itself**, so every number comes from the database |
| Actions | A button sends an event back to the agent | `choices` sends its reply as the user's next message |
| Validation | Validate, send the errors back, retry | Same, inside the agent loop (below) |
| Structure | Flat adjacency list, streamed in messages (`createSurface`, `updateComponents`, …) | One nested JSON document per block. kade doesn't stream and renders in-process |

## Document

```jsonc
{
  "v": 1,                       // protocol version, always 1
  "title": "Revenue by category", // optional
  "params": {                   // optional; one control per param, in this order
    "top":    {"kind": "number", "label": "Categories", "default": 5, "min": 1, "max": 20, "step": 1},
    "status": {"kind": "choice", "label": "Order status", "default": "delivered", "options": ["paid", "shipped", "delivered"]}
  },
  "queries": {                  // read-only SQL by name; {{param}} placeholders
    "rev": "SELECT c.name AS category, SUM(oi.line_total)::float8 AS revenue FROM ... WHERE o.status = {{status}} ... LIMIT {{top}}"
  },
  "layout": [ /* components, top to bottom */ ]
}
```

### Params

- `number` is shown as a slider. `choice` and `column` (`{"kind": "column", "options": [column names]}`) are shown as chips. Changing one re-runs every query that uses it. A slider re-runs when it's released.
- `{{name}}` is replaced with a **literal the app writes itself**:
  - a number is clamped to `min..max`, snapped to `step`, and parenthesised when negative;
  - a choice must be one of its `options` and is single-quoted with `'` escaped;
  - a column must be one of its `options` and is quoted as an identifier where it needs to be (`ORDER BY {{sort}} DESC`).
- Never put a placeholder inside quotes.

### Components

| `type` | Props | Shows |
|---|---|---|
| `text` | `text` | Markdown |
| `row` | `children` | children side by side, wrapping |
| `card` | `title?`, `children` | children in a box |
| `metric` | `label`, `query`, `column`, `row?` (0), `format?`, `prefix?`, `suffix?`, `compare?`, `trend_query?` + `trend_column?` | one value as a stat tile. `compare` adds the change from the params' defaults (a what-if); a trend adds a sparkline |
| `bar_chart` | `query`, `label_column`, `value_column`, `format?`, `max_bars?` (20) | one horizontal bar per row |
| `line_chart` | `query`, `x_column`, `y_column`, `format?` | a line over the rows in query order, labelled with the first and last x and the y range |
| `distribution` | `table`, `column` | the 20 most common values as bars, with "x of y distinct values · n rows". The app resolves the table against the schema, then writes and runs the query itself. It counts toward the 8-query limit |
| `health` | `table?` | the latest `profile_schema` issues, serious ones first, each with a **Fix query** that opens the rows behind it. It says what the profile didn't check (failed checks, unprofiled tables, sampled rows) and only calls the data clean when everything in scope was checked. Offers **Run profile** when there's none |
| `join_path` | `from`, `to` | the shortest foreign-key path as a chain of tables and hops, with **Show in diagram** |
| `table` | `query`, `columns?` (all), `max_rows?` (20) | a small table |
| `sql` | `sql`, `title?` | highlighted SQL, with **Open in editor** and **Run** buttons |
| `schema_table` | `table` | columns, types and PK/FK markers from the schema, with **Show in diagram** |
| `choices` | `prompt?`, `options: [{label, reply?}]`, `multi?`, `submit_label?`, `allow_other?` | quick replies, plus a text field with `allow_other`. Only the latest answer's can be picked |

Outside modules, `execute_statement` takes an optional `preview_sql`. This is a read-only SELECT of the rows an UPDATE or DELETE would change, and the approval card shows its rows above **Run statement**. Each pending call fetches its preview itself, and never reuses a module's rows or another call's.

`format` is one of:
- `number`: thousands separators, at most 2 decimals. This is the default for numbers.
- `percent`: a 0–1 ratio shown as a percentage.
- `plain`: the value exactly as the database returned it.

kade can't decode `numeric` or `date` values (they show as `<unsupported value>`), so module queries cast them: `SUM(total)::float8`, `created_at::date::text`.

## Lifecycle

1. **Prompt.** `UI_PROMPT` (`src/agent/a2ui/prompt.rs`) is appended to the system prompt. It contains the spec in brief and one worked example. A unit test checks that the example is a valid module. A turn is meant to run like this:
   - The agent calls tools first (schema, columns, join paths, profile).
   - Then it sends a final answer with no tool calls. For a data question, that's one short sentence and a module.
   - Modules belong only in that final answer. One written next to a tool call still renders inside the collapsible run, but it isn't checked and its quick replies are inactive.
   - The agent doesn't need to test a module's queries with `select_query`, because the check below runs them.
2. **Check.** When the model gives a final answer (one with no tool calls), `KadeAgent::run_loop` checks every block before the user sees it:
   - **Structure** (`validate.rs`): the version; that every query and param a component names exists; that every placeholder is declared, every param used and every query shown; param ranges and options; and size limits (8 queries, 40 components, nesting depth 4).
   - **Database** (`ToolExecutor::check_module`): each query, including the ones a `distribution` implies, is run once, read-only, with default params. The check confirms the query is a single read-only statement that runs, and that the columns components read exist, even when it returns no rows. It also checks that every value a component shows can be decoded; for a `table` with no `columns` list, that means every column. It also checks that every table and column a component names exists, and that a `join_path`'s tables are connected. Pressing Stop ends the check between queries, and the answer is dropped.
3. **Retry.** If the check finds errors, the draft and a hidden `UiFeedback` message listing them go into history, and the model is asked again. This happens at most twice. The draft is never shown. After that, the answer is shown as it is, and a broken block renders as an error card holding its JSON.
4. **Render.** `AnswerView` (`src/components/project/transcript/a2ui/`) splits an answer into Markdown and modules.
   - `use_run_module_queries` runs each module's bound queries through `ModuleSession` (`src/session/a2ui.rs`), using `SqlDriver::query_read_only_capped`. That runs in a `READ ONLY` transaction that is always rolled back. It reads through a cursor up to the row limit, so a huge result is never loaded whole, and it keeps the column names even when no rows come back.
   - Results are cached by bound SQL. The rows the check already read come along as an `AgentEvent::ModuleRows`, sent just before the answer. `ModuleSession::seed` puts them in that cache, replacing older rows for the same SQL, so the modules show what the answer was checked against without running the queries again.
   - Each run carries a request token. A run that finishes after **Refresh**, `/clear` or newer rows have replaced it is dropped instead of overwriting them.
   - **Refresh** on a module re-runs its queries, and `/clear` forgets everything.

## Adding a component

1. Add a variant to `Component` in `src/agent/a2ui/spec.rs`. If it reads a query, add it to `Component::query`.
2. Add its checks to `check_component` in `validate.rs`. If it reads columns, add them to `referenced_columns`, so the database check covers them.
3. Put the pure part (rows → what's shown) in `data.rs` and unit-test it in `tests.rs`.
4. Add a renderer file in `src/components/project/transcript/a2ui/` and an arm in `render_component`. Use theme token classes only.
5. Add one line describing it to `UI_PROMPT`.
