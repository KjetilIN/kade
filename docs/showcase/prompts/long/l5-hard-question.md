# L5 · Hard question, many steps, multi-turn (60s)

**Output:** `videos/long/l5-hard-question.mp4` · poster `posters/l5-hard-question.jpg` · preview `previews/l5-hard-question.gif`

## /brag prompt

```text
Make a 60-second, 16:9 launch video for kade that shows the agent doing real analytical work: one hard question answered over many steps, then two follow-up turns in the same conversation. kade is a native Rust (Dioxus) desktop SQL client for Postgres with an AI database agent built in.

Pacing: fast-forward feel. The camera rides the transcript as tool rows stream in, with quick ticks as each completes, but key numbers hold long enough to read (about 0.3s per word). Punch in on the failed query, the retry's output and the answer table. Typing is about 24 characters/sec with an amber caret.

Audio: music and SFX only. 118 BPM, minor key, intensity rising each turn (light → groove → drive), with a lift on each answer. Key clicks, ticks per tool row, a soft thunk on the failed query, a chime per answer. Drop on the outro.

Look: the real app's warm dark theme, amber accent, Space Grotesk / Archivo / Space Mono, the hexagon logo. Rebuild every screen from the real components (transcript/*, composer/*, model_picker.rs, mini.rs). Every number comes from read-only queries on the docker sample DB.

Story beats:
1. 0:00–0:04 · "Are our customers coming back?" types itself on black, then "Let's ask kade." with the hexagon drawing on. Whip into the app.
2. 0:04–0:08 · Type "are customers coming back? show repeat rates by cohort" and send. Caption: "Ask the hard one."
3. 0:08–0:21 · A long run: read_schema, read_table_columns (orders), read_table_columns (customers), find_join_path, profile_schema, then select_query fails ("select_query failed", OUTPUT "error returned from database: column o.order_date does not exist"). Muted prose: "Wrong column — orders are dated by created_at. Retrying." The retry expands to ARGUMENT/OUTPUT with the real cohort counts. Two more select_query rows. The composer cycles "Running …" / "Thinking about the results…". Captions: "It maps the schema first.", "Hits an error. Fixes it.", "Every step, visible."
4. 0:21–0:27 · The run collapses to "✓ 9 steps · 1 recovered". Answer: "84% of your customers come back", a cohort table (first-order quarter, customers, back in 90 days, back ever) and bullets. Caption: "84% come back."
5. 0:27–0:39 · Follow-up "which categories bring people back?" → 3 steps → "Category barely moves the needle" with a category table. Caption: "Then dig deeper."
6. 0:39–0:42 · Type /model, the centred picker opens; type "opus" to filter, Enter. The composer now shows claude-opus-4-5. Caption: "Switch to a bigger model."
7. 0:42–0:50 · "show me how those tables connect" → find_join_path (expanded: "Shortest path (4 hops):") → show_in_diagram → mini diagram of customers → orders → order_items → products → categories; the cursor walks the path and each hop lights amber. Caption: "It draws the path."
8. 0:50–0:57 · Pull back to the whole conversation. Caption: "Hard questions. Real answers."
9. 0:57–1:00 · Outro: hexagon, "kade", tagline, github.com/KjetilIN/kade.

Don't show: the Local/custom provider, Connections or Advanced settings, real keys, a slash-command popup.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| Error text `column o.order_date does not exist` | `SELECT o.order_date FROM orders o LIMIT 1` (Postgres' real error; the tool prefixes `error returned from database:`) |
| Orders span Aug 2024 – Aug 2026 | `SELECT min(created_at), max(created_at) FROM orders` → 2024-08-30 … 2026-08-30 |
| Cohort sizes 2,483 / 5,555 / 3,583 / 2,661 / 1,863 / 1,226 / 776 / 561 / 295 | `WITH f AS (SELECT customer_id, min(created_at) first FROM orders GROUP BY 1) SELECT date_trunc('quarter', first)::date, count(*) FROM f GROUP BY 1 ORDER BY 1` |
| 15,977 of 19,003 ordered more than once (84.1%) | `WITH c AS (SELECT customer_id, count(*) n FROM orders GROUP BY 1) SELECT count(*), count(*) FILTER (WHERE n >= 2) FROM c` |
| Back within 90 days 30.4 / 30.5 / 31.3 / 30.5 / 32.7 / 30.9%; back ever 95.0 / 92.7 / 89.3 / 86.0 / 78.9 / 69.6% | per first-order quarter: `bool_or(o.created_at > first AND o.created_at <= first + interval '90 days')` and `bool_or(o.created_at > first)` |
| Median gap between orders 112 days | `percentile_cont(0.5)` over `created_at - lag(created_at) OVER (PARTITION BY customer_id ORDER BY created_at)` → 111.5 |
| 997 customers never ordered | 20,000 customers − 19,003 with orders |
| Category 90-day return: Toys & Games 750 / 33.5%, Jewelry 2,538 / 31.7%, Clothing 1,023 / 31.5%, Books 532 / 29.9%, Grocery 407 / 27.0% | category of the highest-value line in each customer's first order, first orders before 2026-06-01, return within 90 days |
| Join path customers → orders → order_items → products → categories | the schema's foreign keys (find_join_path output format from `schema_tools.rs` / `graph.rs`) |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–4.2 | Hook question → "Let's ask kade." | — |
| 4.2–7.4 | Type the question, send | Ask the hard one. |
| 7.4–21 | 9 tool rows, failed query + retry, expanded output | It maps the schema first. / Hits an error. Fixes it. / Every step, visible. |
| 21–27 | "9 steps · 1 recovered" + cohort answer | 84% come back. |
| 27–39 | Category follow-up | Then dig deeper. |
| 39–41 | /model opus | Switch to a bigger model. |
| 41–50 | Join path + 5-table mini diagram walk | It draws the path. |
| 50–57 | Pull back over the conversation | Hard questions. Real answers. |
| 57–60 | Outro | — |

Music: 118 BPM, minor progression up 3 semitones; intro → light → groove (from 21s) → drive (from 39s); fills at 20s and 38s; drop at 57s.
