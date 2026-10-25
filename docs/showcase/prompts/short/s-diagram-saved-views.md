# Short · Saved views (16.5s)

**Output:** `videos/short/s-diagram-saved-views.mp4` · poster `posters/s-diagram-saved-views.jpg` · preview `previews/s-diagram-saved-views.gif`

## /brag prompt

```text
Make a 16-second, 16:9 feature clip of saved diagram views. Lasso orders, payments and shipments, right-click, choose "Show only these": only those three cards remain and the view bar appears (View · 3 tables · "View name" input · Save view · Exit view). Type "Order fulfilment", click Save view (the input is replaced by Delete view and the toolbar gains a "Views…" picker, which only exists once a view is saved). Exit view, then reopen it from the Views… picker.

Captions: "Focus on just these.", "Save it as a view.", "Back in one click." Music and SFX only, 122 BPM. Standard kade outro.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/). Warm dark theme #15140F / #1E1C16 / #332F24, text #EDE8DD / #B3AC9B / #726C5C, amber #E8A33D accent, sage #7FA876, rust #C9634A, steel #5B8AA6. Space Grotesk for display, Archivo for UI, Space Mono for code. Rebuild every screen from src/components/project/diagram/* with their exact strings; table cards show information_schema data types (bigint, timestamp with time zone, USER-DEFINED) and "~53.5k rows" estimates. Pull every number from the docker sample DB with read-only SELECTs.
```

## Real data used

All read-only `SELECT`s against the docker sample DB (`docker exec kade_db psql -U kade -d kade`):

| On screen | Query |
|---|---|
| View bar strings | `src/components/project/diagram/view_bar.rs` |
| Views… picker only after saving | `src/components/project/diagram/toolbar.rs` (`if !saved_views.is_empty()`) |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–2.4 | Lasso + menu | Focus on just these. |
| 2.4–4.3 | View bar | ″ |
| 4.5–8.8 | Name + Save view + Exit | Save it as a view. |
| 9–13.8 | Reopen from Views… | Back in one click. |
| 14–16.5 | Outro | — |

Music: 122 BPM, `lift` progression −3.
