# Short · Lasso and ask (16.5s)

**Output:** `videos/short/s-diagram-lasso-ask.mp4` · poster `posters/s-diagram-lasso-ask.jpg` · preview `previews/s-diagram-lasso-ask.gif`

## /brag prompt

```text
Make a 16-second, 16:9 feature clip. Shift-drag a lasso around products, product_reviews and order_items on the schema diagram; they get amber rings. Right-click: the menu shows "3 TABLES SELECTED", the names, and the ask input "Ask kade about these tables…". Type "are these reviews from real buyers?" and press Enter. Whip to the Agent tab: the bubble carries the "3 tables from the diagram" pill, read_table_columns and select_query run (ARGUMENT SQL, OUTPUT "reviews unverified / 34358 0"), and the answer says all 34,358 reviews come from real buyers.

Captions: "Select tables, ask away." then "Answers about what you see." Music and SFX only, 124 BPM. Standard kade outro.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/). Warm dark theme #15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D accent, sage #7FA876, rust #C9634A, steel #5B8AA6. Space Grotesk for display, Archivo for UI, Space Mono for code. Rebuild every screen from src/components/project/diagram/* with their exact strings; table cards show information_schema data types (bigint, timestamp with time zone, USER-DEFINED) and "~53.5k rows" estimates. Pull every number from the docker sample DB with read-only SELECTs.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| 34,358 reviews, 0 unverified | `count(*) FILTER (WHERE NOT EXISTS (… orders o JOIN order_items oi …))` over `product_reviews` |
| 2 products with no reviews | `NOT EXISTS` against `product_reviews` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–1.4 | Lasso | Select tables, ask away. |
| 1.7–4.6 | Menu + typing | ″ |
| 4.6–4.9 | Whip | — |
| 4.9–13.8 | Agent run + answer | Answers about what you see. |
| 14–16.5 | Outro | — |

Music: 124 BPM, `dark` progression +2.
