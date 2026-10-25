# L2 · Diagram deep-dive (62s)

**Output:** `videos/long/l2-diagram-deep-dive.mp4` · poster `posters/l2-diagram-deep-dive.jpg` · preview `previews/l2-diagram-deep-dive.gif`

## /brag prompt

```text
Make a 60-second, 16:9 launch video for kade's schema diagram. kade is a native Rust (Dioxus) desktop SQL client for Postgres with an AI database agent built in. Tell it as one session: the agent maps the database, then we tour everything the Diagram tab can do.

Pacing: fast but readable, beats of 3–8s, the camera always moving with punch-in zooms on the exact element and whip-pans between the Agent and Diagram tabs. Typing about 20 characters/sec with an amber caret. Agent text holds long enough to read.

Audio: music and SFX only. Dark electronic track at 112 BPM, cuts on the beat. A breakdown in the middle while relations and the join path play, building back to full energy for the ask-from-diagram finale; the final drop lands on the outro. Key clicks, whooshes on zooms and whips, a tick per completed tool row.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/). Warm dark theme #15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D accent, sage #7FA876, rust #C9634A, steel #5B8AA6. Space Grotesk for display, Archivo for UI, Space Mono for code. Rebuild every screen from src/components/project/diagram/* with their exact strings; table cards show information_schema data types (bigint, timestamp with time zone, USER-DEFINED) and "~53.5k rows" estimates. Pull every number from the docker sample DB with read-only SELECTs.

Story beats:
1. 0:00–0:04 · Black screen: "How does all this data fit together?" types itself, then "Let's ask kade." with the hexagon drawing on. Whip into the app.
2. 0:04–0:09 · Ask "map out this database for me". Tool rows: read_schema, group_domains (expands: ARGUMENT JSON with three groups, OUTPUT "The diagram now shows 3 groups."). Answer: 10 tables in three domains. Caption: "Ask for the big picture."
3. 0:09–0:14 · Whip to the Diagram tab: scattered cards, click Auto-layout, they settle into columns, then the dashed Catalog / Sales / Customers groups fade in. Caption: "Auto-layout, grouped by domain."
4. 0:14–0:17 · Double-click the Customers group label, rename it to "People". Caption: "Make it yours."
5. 0:17–0:23 · Toggle Relations: "profiling…" with a spinning refresh, then "just now" and cardinality labels on every edge. Hover orders: its edges turn amber, everything else fades. Caption: "Real cardinality, measured."
6. 0:23–0:30 · Ask "how do products reach customers?" → find_join_path → the Join path bar slides in (route + multi-line FROM/JOIN SQL, Copy, Dismiss) and the 4-table route glows green. Click Copy, then Dismiss. Caption: "Ask for the path."
7. 0:30–0:36 · Lasso orders, payments, shipments → right-click → Show only these → the view bar (View · 3 tables · View name · Save view · Exit view). Name it "Order fulfilment", Save view, Exit view; the "Views…" picker appears in the toolbar. Caption: "Save focused views."
8. 0:36–0:41 · Click the note badge on payments: the 260px notes panel with an Agent note and a You note. Caption: "Notes the agent remembers."
9. 0:41–0:53 · Lasso products, product_reviews, order_items → right-click → type "are these reviews from real buyers?" into "Ask kade about these tables…" → Agent tab with the "3 tables from the diagram" pill, read_table_columns + select_query (ARGUMENT SQL / OUTPUT), and the answer. Caption: "Ask about what you see."
10. 0:53–0:59 · Pull back over the whole diagram: groups, relations, badge. Caption: "Your schema, understood."
11. 0:59–1:02 · Outro: hexagon, "kade", tagline, github.com/KjetilIN/kade, "Keys stay in your OS keychain".

Don't show: features that don't exist (no Copy toast), the Local/custom provider, Connections or Advanced settings, real keys.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| Cardinality labels 1:N · avg 2.5 / 3.0 / 6.9 / 2.0 / 30.0 / 357 / 62.5, 1:1 | Row-count ratios per foreign key, e.g. `SELECT round(count(*)::numeric / (SELECT count(*) FROM orders), 1) FROM order_items` |
| Row estimates on cards (~53.5k rows etc.) | `pg_class.reltuples`, formatted like `components/format.rs` |
| 10 tables, 3 groups | `information_schema.tables` for `public`; group_domains output string from `src/agent/tools/diagram_tools.rs` |
| Join SQL products → order_items → orders → customers | `join_sql` format from `src/db/schema/graph.rs` |
| Agent note: refunded_at set only on refunds, 1,472 rows | `SELECT count(*) FROM payments WHERE refunded_at IS NOT NULL` (= `status = 'refunded'`) |
| You note: amount = orders.total_amount, 53,520 of 53,520 | `SELECT count(*) FILTER (WHERE p.amount = o.total_amount), count(*) FROM payments p JOIN orders o ON o.id = p.order_id` |
| 34,358 reviews, 0 unverified | `count(*) FILTER (WHERE NOT EXISTS (… orders o JOIN order_items oi … ))` over `product_reviews` |
| 2 products with no reviews | `SELECT count(*) FROM products p WHERE NOT EXISTS (SELECT 1 FROM product_reviews r WHERE r.product_id = p.id)` |
| Average rating 4.34; max 19 reviews per product | `SELECT round(avg(rating), 2) FROM product_reviews`; `max(count(*))` grouped by product |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–4 | Hook → "Let's ask kade." | — |
| 4–9 | group_domains run | Ask for the big picture. |
| 9–14 | Auto-layout + groups | Auto-layout, grouped by domain. |
| 14–17 | Rename group | Make it yours. |
| 17–23 | Relations + hover | Real cardinality, measured. |
| 23–30 | Join path bar | Ask for the path. |
| 30–36 | Saved view | Save focused views. |
| 36–41 | Notes panel | Notes the agent remembers. |
| 41–53 | Lasso → ask → answer | Ask about what you see. |
| 53–59 | Full diagram | Your schema, understood. |
| 59–62 | Outro | — |

Music: 112 BPM, `dark` progression, breakdown 17.5–30s, light 30–41s, build 41–45s, hit at 44.9s, drop at 59s.
