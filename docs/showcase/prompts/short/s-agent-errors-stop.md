# Short · Stop, notices and /clear (20s)

**Output:** `videos/short/s-agent-errors-stop.mp4` · poster `posters/s-agent-errors-stop.jpg` · preview `previews/s-agent-errors-stop.gif`

## /brag prompt

```text
Make a 20-second, 16:9 feature clip for kade showing how its AI agent handles stopping and failure. Music and SFX only, a light 118 BPM loop. Match the real app's warm dark theme, amber accent and fonts. Rebuild the UI from transcript/notice_banner.rs and agent/runtime/error.rs with their exact copy. No hook; open mid-conversation.

1. 0:00–0:05 · Type "compare monthly revenue for every category since 2024", send. read_schema finishes, read_table_columns is running — click the red stop button. A soft "Cancelled." notice appears. Caption: "Stop any turn, any time."
2. 0:05–0:13 · Ask "list every product's monthly sales trend". Tool rows stream in fast, the run collapses to "25 steps" and the amber notice "Stopped after 25 steps without reaching an answer — try a narrower question." appears. Then "try again" → red alert "Anthropic rejected the request — the saved key looks invalid. Check it in Settings." with an Open Settings button. Caption: "Errors in plain words."
3. 0:13–0:17 · Type /clear (amber), send → the transcript empties to "Ask a question about your database in Agent mode." Caption: "Start fresh with /clear."
4. 0:17–0:20 · Outro with github.com/KjetilIN/kade.
```

## Real data used

| On screen | Source |
|---|---|
| "Essential Biography … 106 units sold" (earlier turn) | `SELECT p.name, p.sku, SUM(oi.quantity) … ORDER BY 3 DESC LIMIT 1` |
| 25-step limit | `DEFAULT_MAX_ITERATIONS = 25` in `src/agent/runtime/config.rs` |
| Banner copy and tiers (soft / notice / alert) | `AgentError::notice()` and `provider_notice()` in `src/agent/runtime/error.rs` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–5 | Stop a running turn → "Cancelled." | Stop any turn, any time. |
| 5–13 | Step-limit notice, invalid-key alert + Open Settings | Errors in plain words. |
| 13–17.5 | /clear | Start fresh with /clear. |
| 17.5–20 | Outro | — |

Music: 118 BPM, "dark" progression, light loop, drop at 17.5s.
