# Short · Agent tool run (17s)

**Output:** `videos/short/s-agent-tool-run.mp4` · poster `posters/s-agent-tool-run.jpg` · preview `previews/s-agent-tool-run.gif`

## /brag prompt

```text
Make a 17-second, 16:9 clip of kade's agent answering one question, so viewers see exactly what it does. No hook, start in motion on the composer.

Type "how do customers pay, and how often are they refunded?" and send. Tool rows stream in with amber spinners and shimmering "Running X…" labels, then flip to "Tool X" with an amber check: read_schema, read_table_columns (payments chip), select_query. The select_query row expands to ARGUMENT (highlighted SQL) and OUTPUT (raw rows) while the composer says "Thinking about the results…". The run collapses to "✓ 3 steps" and the answer appears: "Payments split almost evenly", a method table and a bullet. Captions: "Ask in plain English.", "Watch every step.", "Get a real answer." End on the outro.

Music and SFX only: 124 BPM groove, ticks per tool row, chime on the answer. Real strings from transcript/tool_row.rs and run_group.rs; numbers from the sample DB.
```

## Real data used

| On screen | Query |
|---|---|
| debit_card 18,021 / 476 refunded (2.6%), paypal 17,872 / 495 (2.8%), credit_card 17,627 / 501 (2.8%) | `SELECT method, count(*), count(*) FILTER (WHERE status = 'refunded') FROM payments GROUP BY 1 ORDER BY 2 DESC` |
| 1,472 of 53,520 refunded | `SELECT count(*), count(*) FILTER (WHERE status = 'refunded') FROM payments` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–2.75 | Type + send | Ask in plain English. |
| 2.75–9 | 3 tool rows, select_query expanded | Watch every step. |
| 9–14.5 | "✓ 3 steps" + answer | Get a real answer. |
| 14.5–17 | Outro | — |

Music: 124 BPM, "lift" progression +2, groove, fill at 8.4s.
