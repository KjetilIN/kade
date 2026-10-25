# Short · Auto-layout and domain groups (17s)

**Output:** `videos/short/s-diagram-groups-layout.mp4` · poster `posters/s-diagram-groups-layout.jpg` · preview `previews/s-diagram-groups-layout.gif`

## /brag prompt

```text
Make a 17-second, 16:9 feature clip. A scattered schema diagram; click Auto-layout in the toolbar and the cards glide into columns. Cut to the Agent tab: "group the tables into domains" → group_domains (ARGUMENT JSON with Catalog / Sales / Customers, OUTPUT "The diagram now shows 3 groups."). Back on the diagram the dashed group regions fade in (amber, steel, green). Double-click the Customers label ("Double-click to rename"), type "People", Enter.

Captions: "One click to tidy up.", "The agent finds the domains.", "Rename with a double-click." Music and SFX only, 120 BPM. Standard kade outro.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/). Warm dark theme #15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D accent, sage #7FA876, rust #C9634A, steel #5B8AA6. Space Grotesk for display, Archivo for UI, Space Mono for code. Rebuild every screen from src/components/project/diagram/* with their exact strings; table cards show information_schema data types (bigint, timestamp with time zone, USER-DEFINED) and "~53.5k rows" estimates. Pull every number from the docker sample DB with read-only SELECTs.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| group_domains output | `src/agent/tools/diagram_tools.rs` ("The diagram now shows {n} groups") |
| Row estimates | `pg_class.reltuples` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–4 | Auto-layout | One click to tidy up. |
| 4.2–6.8 | group_domains run | The agent finds the domains. |
| 6.8–9 | Groups fade in | ″ |
| 9.2–14.3 | Rename to People | Rename with a double-click. |
| 14.5–17 | Outro | — |

Music: 120 BPM, `minor` progression +3.
