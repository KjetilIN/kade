# Short · Relations overlay (16s)

**Output:** `videos/short/s-diagram-relations.mp4` · poster `posters/s-diagram-relations.jpg` · preview `previews/s-diagram-relations.gif`

## /brag prompt

```text
Make a 16-second, 16:9 feature clip of kade's Relations overlay on the schema diagram. Start in the Diagram tab with the camera already moving. Click the Relations switch in the toolbar: "profiling…" with a spinning refresh, then "just now", and every edge gets its observed cardinality ("1:N · avg 2.5", "1:1"). Then hover orders, then products: the hovered table's edges and labels turn amber and everything else fades.

Captions: "Real cardinality, from your data." then "Hover a table to focus it." Music and SFX only, a 118 BPM groove. End on the standard kade outro.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/). Warm dark theme #15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D accent, sage #7FA876, rust #C9634A, steel #5B8AA6. Space Grotesk for display, Archivo for UI, Space Mono for code. Rebuild every screen from src/components/project/diagram/* with their exact strings; table cards show information_schema data types (bigint, timestamp with time zone, USER-DEFINED) and "~53.5k rows" estimates. Pull every number from the docker sample DB with read-only SELECTs.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| Cardinality labels 1:N · avg 2.5 / 3.0 / 6.9 / 2.0 / 30.0 / 357 / 62.5, 1:1 | Row-count ratios per foreign key, e.g. `SELECT round(count(*)::numeric / (SELECT count(*) FROM orders), 1) FROM order_items` |
| Row estimates on cards (~53.5k rows etc.) | `pg_class.reltuples`, formatted like `components/format.rs` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–1.8 | Diagram, cursor to Relations | Real cardinality, from your data. |
| 1.8–3 | profiling… | ″ |
| 3–5.6 | Labels pop in | ″ |
| 6–10 | Hover orders | Hover a table to focus it. |
| 10–13 | Hover products | ″ |
| 13.5–16 | Outro | — |

Music: 118 BPM, `lift` progression +2.
