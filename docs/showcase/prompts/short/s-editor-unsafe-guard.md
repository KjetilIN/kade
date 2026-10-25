# Short · Unsafe query guard (16s)

**Output:** `videos/short/s-editor-unsafe-guard.mp4` · poster `posters/s-editor-unsafe-guard.jpg` · preview `previews/s-editor-unsafe-guard.gif`

## /brag prompt

```text
Make a 16-second, 16:9 feature clip of kade's no-WHERE guard. Type UPDATE orders SET status = 'cancelled' and press Enter: the "Confirm Query" dialog lands — "This has no WHERE clause, so it will affect every row in the following table:", "Statement 1: orders", Cancel / Run anyway. Click Cancel, reopen the composer, add WHERE id = 4021 and run: it goes straight through ("Query returned no rows.", 0 rows · 2ms). Captions: "No WHERE? kade asks first." / "Scoped updates run right away." Light 116 BPM loop, thunk on the dialog, 2.5s outro. Rebuild from sql/statements.rs, confirm_unsafe_query.rs and dialog/confirm.rs.
```

## Real data used

| On screen | Source |
|---|---|
| "Query returned no rows." | kade's output for any statement that returns no rows (`db/result/mod.rs`) |
| 0 rows · 2ms | psql `\timing` of an equivalent scoped `UPDATE … WHERE id = …` that touches no rows; nothing was written to the database |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–2.4 | Type the UPDATE | No WHERE? kade asks first. |
| 2.5–5.2 | Confirm Query → Cancel | No WHERE? kade asks first. |
| 5.7–13.5 | Add WHERE, run | Scoped updates run right away. |
| 13.5–16 | Outro | — |

Music: 116 BPM, 'minor' +3, light groove.
