# Short · Table notes (16s)

**Output:** `videos/short/s-diagram-notes.mp4` · poster `posters/s-diagram-notes.jpg` · preview `previews/s-diagram-notes.gif`

## /brag prompt

```text
Make a 16-second, 16:9 feature clip of kade's table notes. The payments card has an amber note badge; click it and the 260px notes panel slides in: an Agent note on refunded_at and a You note on amount, each with author, column and age. Click "Add a note…", type "debit_card is the most common method — 18,021 payments.", Enter: a new You · just now note appears and the badge goes to 3. Cut to the Agent tab: read_table_columns on payments, whose OUTPUT ends with "Notes saved for these tables:" listing all three notes.

Captions: "Notes live on the diagram.", "Add what you know.", "The agent reads them next time." Music and SFX only, 114 BPM. Standard kade outro.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/). Warm dark theme #15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D accent, sage #7FA876, rust #C9634A, steel #5B8AA6. Space Grotesk for display, Archivo for UI, Space Mono for code. Rebuild every screen from src/components/project/diagram/* with their exact strings; table cards show information_schema data types (bigint, timestamp with time zone, USER-DEFINED) and "~53.5k rows" estimates. Pull every number from the docker sample DB with read-only SELECTs.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| refunded_at set only on refunds, 1,472 rows | `SELECT count(*) FROM payments WHERE refunded_at IS NOT NULL` |
| amount = orders.total_amount, 53,520 of 53,520 | `count(*) FILTER (WHERE p.amount = o.total_amount)` over payments ⋈ orders |
| debit_card 18,021 | `SELECT method, count(*) FROM payments GROUP BY 1` |
| payments columns and types, ~53520 rows | `information_schema.columns.data_type`, `pg_class.reltuples`; output format from `describe_table` + `agent_context` (`src/state/notes.rs`) |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–1.6 | Badge click | Notes live on the diagram. |
| 1.6–5.6 | Notes panel | ″ |
| 5.8–9.4 | Add a note | Add what you know. |
| 9.6–13.3 | Agent sees the notes | The agent reads them next time. |
| 13.5–16 | Outro | — |

Music: 114 BPM, `warm` progression +1.
