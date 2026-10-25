# L3 · SQL power user (60s)

**Output:** `videos/long/l3-sql-power-user.mp4` · poster `posters/l3-sql-power-user.jpg` · preview `previews/l3-sql-power-user.gif`

## /brag prompt

```text
Make a 60-second, 16:9 launch video for kade aimed at people who prefer writing SQL themselves. kade is a native Rust (Dioxus) desktop SQL client for Postgres. Tell it as one continuous editor session.

Pacing: driving but readable. Beats of 4–8s, punch-in zooms on the exact UI element, character-by-character typing (~22–26 chars/sec) with an amber caret, a visible cursor for clicks and drags. Hold every caption and error message long enough to read.

Audio: music and SFX only. Electronic track at 124 BPM with extra hi-hat drive, a short filtered dip during the cell-value moment, back to full energy for errors. Soft key clicks, ticks when an autocomplete suggestion is accepted, whooshes on zooms, a low thunk when an error card or dialog lands, drop on the outro.

Look: kade's warm dark theme (#15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D, sage, rust, steel), Space Grotesk / Archivo / Space Mono, the amber hexagon logo.

Faithfulness: rebuild from composer/sql_editor.rs, sql/autocomplete.rs, sql/parser.rs, output/results_table/*, error_display.rs, db/query_error/*, confirm_unsafe_query.rs, schema_browser/* and dialog/settings/*. Autocomplete pops up above the editor and lists schema matches before keywords. Inline parse errors are a wavy underline whose message only shows as a hover tooltip. Running a query collapses the composer to the one-line pill (SQL text kept). The results header reads "LATEST QUERY · …"; pages are 500 rows, capped at the 1,000-row default limit; the stats line is "N rows · Xms". Only select int/text/timestamp columns (kade shows NUMERIC and enum cells as "<unsupported value>"). Every row and number comes from the docker sample DB.

Story beats:
1. 0:00–0:04 · "Prefer writing SQL yourself?" types itself, then "Let's use kade." with the hexagon drawing on. Whip in.
2. 0:04–0:09 · Type SELECT id, order_id, method, created_at, refunded_at FROM, filter the schema browser to "pay", expand payments (column types, PK badge), click it to insert. Caption: "Your schema, one click away."
3. 0:09–0:15 · WHERE st → accept "status"; = 'refunded' ORDER re → accept "refunded_at"; the wavy underline appears, hover shows "expected By, found Identifier"; fix to ORDER BY. Caption: "Autocomplete. Inline errors."
4. 0:15–0:21 · Enter: 1472 rows · 6ms, Displaying 1-500 of 1000 rows. Sort order_id ↑ then ↓, drag-resize method, drag refunded_at before created_at, Next page. Caption: "Sort. Resize. Reorder."
5. 0:21–0:25 · Right-click a cell (Copy cell / Copy row / Copy table), open Export (Export CSV / Export JSON). Caption: "Copy anything. Export everything."
6. 0:25–0:31 · A purchase-history query: click a value cut off at 160 characters to open the "Cell value" dialog. Caption: "Long values, in full."
7. 0:31–0:39 · SELECT … emial FROM customers … → UNDEFINED COLUMN card, "Column emial does not exist.", raw Postgres message, "Did you mean email? — click to fix and re-run" → the fixed row. Caption: "Errors that tell you the fix."
8. 0:39–0:45 · UPDATE orders SET status = 'cancelled' → "Confirm Query" dialog, "Statement 1: orders", Cancel. Caption: "It catches the scary ones."
9. 0:45–0:51 · ⌘R refreshes the schema ("Refreshing…"), ⌘, opens Settings → Keymap / Hotkeys with ⌘N, ⌘O, ⌘R highlighted. Caption: "Every shortcut, yours."
10. 0:51–0:57 · Slow push on the full window. Caption: "Write SQL. kade keeps up."
11. 0:57–1:00 · Outro: hexagon, "kade", tagline, github.com/KjetilIN/kade.

Don't show: the Local/custom provider, Connections or Advanced settings content, real keys, a slash-command popup.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`); timings from psql `\timing`.

| On screen | Query |
|---|---|
| 1472 rows · 6ms; grid rows; page 2; sorted states | `SELECT id, order_id, method, created_at, refunded_at FROM payments WHERE status = 'refunded' ORDER BY refunded_at` (sorts/pages computed over the first 1,000 rows, as the app does client-side) |
| Purchase history, 20 rows · 154ms, the Cell value text | `SELECT c.email, string_agg(p.name, ', ' ORDER BY o.created_at) AS purchase_history FROM customers c JOIN orders o … GROUP BY c.id, c.email ORDER BY count(*) DESC LIMIT 20` |
| `column "emial" does not exist`; fixed row 4021 · Christopher · christopher.jackson2@example.com; 1 rows · 1ms | `SELECT id, first_name, emial FROM customers WHERE id = 4021` (fails), then with `email` |
| payments columns and types in the schema browser | `information_schema.columns` for `payments` (enum shows as `USER-DEFINED`) |

Not run: the `UPDATE` is only submitted to the confirmation dialog and cancelled.

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–4 | Hook | — |
| 4–9.5 | Schema browser filter, expand, click-to-insert | Your schema, one click away. |
| 9.5–15.2 | Column autocomplete, inline ORDER-without-BY marker + tooltip, fix | Autocomplete. Inline errors. |
| 15.2–21 | Run, sort ↑/↓, resize, reorder, next page | Sort. Resize. Reorder. |
| 21–25.4 | Copy menu, export menu | Copy anything. Export everything. |
| 25.5–31 | Cell value dialog | Long values, in full. |
| 31–39 | Undefined column → Did you mean email? → re-run | Errors that tell you the fix. |
| 39–45.4 | UPDATE without WHERE → Confirm Query → Cancel | It catches the scary ones. |
| 45.4–51.4 | ⌘R refresh, ⌘, keymap | Every shortcut, yours. |
| 51.4–57 | Wide push | Write SQL. kade keeps up. |
| 57–60 | Outro | — |

Music: 124 BPM, 'lift' progression +2 semitones, drive groove, break 25.4–31, hit at 31.5, drop at 57.
