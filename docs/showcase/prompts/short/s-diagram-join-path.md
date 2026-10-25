# Short · Join path (16s)

**Output:** `videos/short/s-diagram-join-path.mp4` · poster `posters/s-diagram-join-path.jpg` · preview `previews/s-diagram-join-path.gif`

## /brag prompt

```text
Make a 16-second, 16:9 feature clip of kade's join paths. Type "how do customers connect to their order items?" into the agent composer and send. The find_join_path row runs and expands: ARGUMENT {"from": "customers", "to": "order_items"} and the real OUTPUT ("Shortest path (2 hops):", the hop lines, "SQL:" with FROM/JOIN lines). A one-line answer. Whip to the Diagram tab: the Join path bar slides in with the route and SQL, the customers → orders → order_items route glows green, the rest fades. Click Copy, then Dismiss.

Captions: "Ask how tables connect." then "The route, highlighted." Music and SFX only, 116 BPM. Standard kade outro.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/). Warm dark theme #15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D accent, sage #7FA876, rust #C9634A, steel #5B8AA6. Space Grotesk for display, Archivo for UI, Space Mono for code. Rebuild every screen from src/components/project/diagram/* with their exact strings; table cards show information_schema data types (bigint, timestamp with time zone, USER-DEFINED) and "~53.5k rows" estimates. Pull every number from the docker sample DB with read-only SELECTs.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| Output text | `find_join_path` in `src/agent/tools/schema_tools.rs`, `describe_hop` and `join_sql` in `src/db/schema/graph.rs` |
| 3.0 orders per customer, 2.5 items per order | `count(orders)/count(customers)`, `count(order_items)/count(orders)` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–2.3 | Type + send | Ask how tables connect. |
| 2.3–5.9 | find_join_path + answer | ″ |
| 5.9–6.2 | Whip | — |
| 6.3–13.3 | Join path bar, Copy, Dismiss | The route, highlighted. |
| 13.5–16 | Outro | — |

Music: 116 BPM, `warm` progression −2.
