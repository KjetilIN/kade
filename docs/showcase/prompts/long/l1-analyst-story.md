# L1 · Analyst story (63s)

**Output:** `videos/long/l1-analyst-story.mp4` · poster `posters/l1-analyst-story.jpg` · preview `previews/l1-analyst-story.gif`

## /brag prompt

```text
Make a 60-second, 16:9 launch video for kade, told as one continuous story: an analyst asks their database questions and kade answers. kade is a native Rust (Dioxus) desktop SQL client for Postgres with an AI database agent built in.

Pacing: fast but readable. Beats run about 4–9s. The camera always moves, with punch-in zooms on the exact UI element and whip-pans between tabs. Typing is about 20 characters/sec, character by character, with an amber caret. Any agent text the viewer should read holds at least about 0.3s per word once fully visible. The diagram section gets the most time.

Audio: music and SFX only, no voiceover. Driving electronic track at 120 BPM, cuts on the beat. A short breakdown while the diagram builds, back to full energy for "ask from the diagram". Soft key clicks, whooshes on zooms and whips, a low thunk when a dialog lands, a soft tick when each tool row completes. The final drop lands on the outro.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/). Warm dark theme #15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D accent, sage #7FA876, rust #C9634A, steel #5B8AA6. Space Grotesk for display, Archivo for UI, Space Mono for code. The logo is the amber hexagon with the circuit trace.

Faithfulness: rebuild every screen from the real components and their exact strings (transcript/*, composer/*, diagram/*, mini.rs, join_path_bar.rs). Tool rows read "Running X…" then "Tool X" with an amber check, table chip and chevron; an expanded row shows ARGUMENT and OUTPUT; prose is interleaved and muted; the run collapses to "✓ N steps". There is no slash-command popup. Pull every number from the docker sample DB.

Story beats:
1. 0:00–0:04 · The question. Black screen, "Which product actually sells best?" types itself, then "Let's ask kade." with the hexagon drawing on. Whip into the app.
2. 0:04–0:10 · Ask. Wide workspace, punch into the composer (Agent mode, model name), type "which product sells best — and how are its reviews?", send. Caption: "Ask in plain English."
3. 0:10–0:17 · Tool rows one at a time with muted prose: read_schema, read_table_columns (order_items), find_join_path, select_query (expands to ARGUMENT/OUTPUT). Caption: "Every step, visible."
4. 0:17–0:22 · Collapse to "✓ N steps"; markdown answer with heading, reviews table, amber "–" bullets. Caption: "Real answers. Real data."
5. 0:22–0:28 · Follow-up "what else do those buyers purchase? show me how the tables connect" → find_join_path, select_query, show_in_diagram → mini diagram card; hover turns edges amber. Caption: "It draws what it finds."
6. 0:28–0:32 · The agent proposes a note on payments.refunded_at; Save note. Caption: "It remembers your data."
7. 0:32–0:41 · Open in diagram: auto-layout, groups, Relations → "profiling…" → cardinality labels, join path bar customers → orders → order_items. Captions: "See how it all connects.", "Real cardinality, from your data."
8. 0:41–0:47 · Lasso three tables, right-click, "What's missing or odd here?", answer with the "3 tables from the diagram" pill. Caption: "Ask about what you see."
9. 0:47–0:55 · SQL mode: type SELECT id, customer_id, created_at FROM, filter "ord" and click orders to insert it, WHERE st → accept "status", = 'delivered', Enter (the composer collapses to its pill; 40065 rows · 13ms), sort created_at ↑, open the download icon's Export CSV / Export JSON menu; then DELETE FROM orders; → Confirm Query ("Statement 1: orders", Cancel / Run anyway). Captions: "Or write SQL yourself.", "It catches the scary ones."
10. 0:55–0:58 · /model turns amber, centred model picker, pick one. Caption: "Your model, your key."
11. 0:58–1:02 · Outro: hexagon, "kade", tagline, github.com/KjetilIN/kade, "Keys stay in your OS keychain".

Don't show: the Local/custom provider, Connections or Advanced settings, real keys, a slash-command popup.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| 106 / 105 / 103 units, SKUs | `SELECT p.name, p.sku, SUM(oi.quantity) FROM order_items oi JOIN products p ON p.id = oi.product_id GROUP BY p.id ORDER BY 3 DESC LIMIT 3` |
| Reviews 4/2/1/1, avg 4.13 of 8 | `SELECT rating, count(*) FROM product_reviews WHERE product_id = 555 GROUP BY rating` |
| 47 buyers; Office Supplies 43, Books 42, Home & Kitchen 37 | buyers of product 555, their other order lines grouped by category |
| 1,472 refunded payments | `SELECT count(*) FROM payments WHERE refunded_at IS NOT NULL` (equals `status = 'refunded'`) |
| 6,480 orders without payment (3,436 cancelled + 3,044 pending) | `NOT EXISTS` against `payments`, grouped by status |
| 12,715 orders without shipment | `NOT EXISTS` against `shipments` |
| Cardinality 2.5 / 3.0 / 6.9 / 2.0 / 30.0 / 357 / 62.5 | row-count ratios per relation |
| Delivered-orders grid, 40065 rows · 13ms | `SELECT id, customer_id, created_at FROM orders WHERE status = 'delivered'` (first rows in heap/id order; the `created_at` ↑ sort is applied client-side to the first 1,000 rows, the default row limit; timing from psql `\timing`). Only int/timestamp columns: kade renders NUMERIC and enum cells as `<unsupported value>` |
| `DELETE FROM orders;` | never executed — it only reaches the Confirm Query dialog |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–4 | Hook question → "Let's ask kade." | — |
| 4–8 | Ask | Ask in plain English. |
| 8–17 | 5-step run, SQL + output | Every step, visible. |
| 17–22 | Answer | Real answers. Real data. |
| 22–29 | Follow-up + mini diagram | It draws what it finds. |
| 29–33 | Note approval | It remembers your data. |
| 33–43 | Diagram, relations, join path | See how it all connects. / Real cardinality, from your data. |
| 43–49.5 | Lasso + ask | Ask about what you see. |
| 49.5–57.3 | SQL editor + DELETE guard | Or write SQL yourself. / It catches the scary ones. |
| 57.3–60 | /model | Your model, your key. |
| 60–63 | Outro | — |

Music: 120 BPM, D minor progression, breakdown 32–42s, drop at 60s.
