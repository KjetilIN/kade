# Short · Results grid (19s)

**Output:** `videos/short/s-results-grid.mp4` · poster `posters/s-results-grid.jpg` · preview `previews/s-results-grid.gif`

## /brag prompt

```text
Make a 19-second, 16:9 feature clip of kade's results table. Start on 1472 refunded payments (Displaying 1-500 of 1000 rows). Click order_id twice (↑ then ↓), drag-resize the method column, drag refunded_at in front of created_at, click Next (501-1000). Right-click a cell for Copy cell / Copy row / Copy table, then open the download icon's Export CSV / Export JSON menu. Cut to a purchase-history query and click a value cut off at 160 characters to open the "Cell value" dialog. Captions: "Sort, resize, reorder." / "Copy or export anything." / "Long values, in full." 122 BPM groove, clicks and whooshes, 2.5s outro. Rebuild from output/results_table/*; only int/text/timestamp columns (NUMERIC and enum cells show as "<unsupported value>").
```

## Real data used

| On screen | Query |
|---|---|
| Payments grid, sorts, page 2, 1472 rows · 6ms | `SELECT id, order_id, method, created_at, refunded_at FROM payments WHERE status = 'refunded' ORDER BY refunded_at` |
| Purchase history and the Cell value text, 20 rows · 154ms | `SELECT c.email, string_agg(p.name, ', ' ORDER BY o.created_at) AS purchase_history … LIMIT 20` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–4.5 | Sort ↑/↓, resize, reorder | Sort, resize, reorder. |
| 4.5–9.4 | Next page, copy menu, export menu | Copy or export anything. |
| 9.5–16.5 | Cell value dialog | Long values, in full. |
| 16.5–19 | Outro | — |

Music: 122 BPM, 'lift' −3, groove.
