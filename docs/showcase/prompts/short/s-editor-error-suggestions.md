# Short · Query errors with a fix (16s)

**Output:** `videos/short/s-editor-error-suggestions.mp4` · poster `posters/s-editor-error-suggestions.jpg` · preview `previews/s-editor-error-suggestions.gif`

## /brag prompt

```text
Make a 16-second, 16:9 feature clip of kade's classified query errors. Inside the app, type SELECT id, first_name, emial FROM customers WHERE id = 4021 and run it. The error card lands with a thunk: UNDEFINED COLUMN, "Column emial does not exist.", the raw Postgres message, and an amber "Did you mean email? — click to fix and re-run" button, plus "Ask kade to fix this" and "Copy error". Click the suggestion; the corrected query runs and shows the real row. Captions: "Errors, explained." / "One click to fix and re-run." Light 112 BPM loop, thunk on the error, chime on the fix, 2.5s outro. Rebuild from error_display.rs and db/query_error/*.
```

## Real data used

| On screen | Query |
|---|---|
| `error returned from database: column "emial" does not exist` | `SELECT id, first_name, emial FROM customers WHERE id = 4021` |
| 4021 · Christopher · christopher.jackson2@example.com · 1 rows · 1ms | `SELECT id, first_name, email FROM customers WHERE id = 4021` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–3 | Type the query, run | Errors, explained. |
| 3.25–6.2 | Error card, hover suggestion | Errors, explained. |
| 6.2–13.5 | Fix and re-run, result | One click to fix and re-run. |
| 13.5–16 | Outro | — |

Music: 112 BPM, 'dark' +1, light groove.
