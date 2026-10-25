# Short · Model picker (13s)

**Output:** `videos/short/s-agent-model-picker.mp4` · poster `posters/s-agent-model-picker.jpg` · preview `previews/s-agent-model-picker.gif`

## /brag prompt

```text
Make a 13-second, 16:9 clip of switching kade's AI model mid-conversation. No hook, start in motion on the composer, with a finished answer above it.

Type "/model": the token turns amber inline (there is no popup list). The centred model picker opens: "/model" in the header, "Switch model" on the right, sections ANTHROPIC / OPENAI / OPENCODE GO with green dots, model ids and descriptions, an amber check on the current model, and footer hints ↑↓ navigate · ↵ select · esc close. OPENCODE GO briefly shows "Updating models…" while its live list refreshes. Arrow down three times, then type "kimi" to filter to kimi-k3 and kimi-k2.7-code, and press Enter. The composer's model label now reads kimi-k3 and pulses amber; type a follow-up and send. Captions: "Type /model.", "Filter any provider.", "Switch mid-conversation." End on the outro.

Music and SFX only: 122 BPM light groove, ticks on each arrow key. Strings from composer/model_picker.rs and agent/provider/catalog.rs.
```

## Real data used

| On screen | Source |
|---|---|
| Model ids and descriptions | `src/agent/provider/catalog.rs` (curated lists; kimi-k2.7-code from the OpenCode Go list) |
| "Updating models…" | `model_picker.rs`: shown in a provider header while its live list refreshes |
| Background answer (1,472 of 53,520 refunded) | `SELECT count(*), count(*) FILTER (WHERE status = 'refunded') FROM payments` |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–0.85 | Type /model (amber) | Type /model. |
| 0.85–3.5 | Picker opens, "Updating models…", ↓ ↓ ↓ | Type /model. |
| 3.5–5.3 | Type "kimi" to filter, Enter | Filter any provider. |
| 5.3–10.5 | Composer shows kimi-k3, type + send a follow-up | Switch mid-conversation. |
| 10.5–13 | Outro | — |

Music: 122 BPM, "warm" progression −2, light.
