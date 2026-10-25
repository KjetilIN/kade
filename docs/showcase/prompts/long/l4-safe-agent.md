# L4 · Safe agent (63s)

**Output:** `videos/long/l4-safe-agent.mp4` · poster `posters/l4-safe-agent.jpg` · preview `previews/l4-safe-agent.gif`

## /brag prompt

```text
Make a 60-second, 16:9 launch video for kade about trust: why it's safe to point an AI agent at your production Postgres. kade is a native Rust (Dioxus) desktop SQL client for Postgres with an AI database agent built in.

Pacing: fast but readable, calmer and more confident than the other promos. Beats of 4–9s, the camera always moving with punch-ins on the exact UI element. Typing about 25–30 characters/sec with an amber caret.

Audio: music and SFX only. A warm electronic track at 116 BPM that builds towards the end, with a breakdown while the settings window is open. Key clicks, whooshes on zooms, a low thunk when an approval card or error banner lands, a soft tick per finished tool row. The drop lands on the outro.

Look: match the real app (tailwind.css, src/theme/mod.rs, assets/fonts/) — warm dark theme, amber accent, Space Grotesk / Archivo / Space Mono.

Faithfulness: rebuild every screen from the real components and their exact strings: components/unlock.rs, dialog/settings/* (provider_key.rs, agent.rs), transcript/approvals.rs, transcript/notice_banner.rs, agent/runtime/error.rs, agent/tools/executor.rs, db/driver.rs. Never show a real key — the key field only shows masked dots. Pull every number from the docker sample DB.

Story beats:
1. 0:00–0:04 · "Can you trust AI with your data?" types itself, then "Let's ask kade." with the hexagon drawing on. Whip in.
2. 0:04–0:09 · Unlock screen: "Unlock kade", the keychain line, click "Unlock with Touch ID or password" → "Waiting for you…" → unlocked. Caption: "Your keys stay in your keychain."
3. 0:09–0:15 · Settings → Providers → Anthropic: "An API key is saved in the system keychain.", paste a masked key into "Replace API key", Save key → "API key saved.", field empties. Caption: "Saved to the keychain. Never shown again."
4. 0:15–0:22 · Ask "cancel pending orders older than a year". select_query counts them (ARGUMENT + OUTPUT 1747). The agent then tries the UPDATE through select_query and it fails with "Only read-only statements are allowed here (SELECT, WITH, EXPLAIN, SHOW, TABLE, VALUES)." Caption: "Every read runs read-only."
5. 0:22–0:28 · The "Run this statement?" card: Affects: orders, "Changes rows", the UPDATE, Reject ⌘N / Run statement ⌘Y. The composer says "Waiting on your approval above". Reject → "execute_statement failed", answer "Okay — nothing changed." Caption: "Writes wait for your approval."
6. 0:28–0:37 · "drop the suppliers table — we don't use it" → read_table_columns (suppliers), the agent notes products.supplier_id still references it, then a "Destructive" approval card for DROP TABLE suppliers. Reject. Caption: "Destructive ones are flagged."
7. 0:37–0:44 · Settings → Agent: "Run destructive queries without asking" is off; clicking it opens the red "Allow destructive queries?" confirmation; Cancel. Caption: "Skipping approval is opt-in."
8. 0:44–0:51 · A long question starts running; click the red stop button → soft "Cancelled." notice. Caption: "Stop any turn, any time."
9. 0:51–0:57 · Alert banners: "Hit Anthropic's rate limit — wait a moment and try again." and "Anthropic rejected the request — the saved key looks invalid. Check it in Settings." with Open Settings. Caption: "Errors in plain words."
10. 0:57–1:00 · Type /clear (amber), send → empty transcript. Caption: "Start fresh with /clear."
11. 1:00–1:03 · Outro: hexagon, "kade", tagline, github.com/KjetilIN/kade, "Keys stay in your OS keychain".

Don't show: the Local/custom provider, Connections or Advanced settings content, any real key or password.
```

## Real data used

| On screen | Query |
|---|---|
| 1,747 pending orders older than a year | `SELECT count(*) FROM orders WHERE status = 'pending' AND created_at < now() - interval '1 year'` (now() = 2026-10-25) |
| All 5,000 products have a supplier | `SELECT count(*), count(DISTINCT supplier_id) FROM products` → 5000, 80 |
| Sidebar row counts | the schema browser's approximate counts (`~60.0k` orders etc.) |

No statement in the video is executed: both approval cards are rejected, matching the runtime's "The user declined this tool call."

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–4 | Hook | — |
| 4–9 | Touch ID unlock | Your keys stay in your keychain. |
| 9–15 | Provider key saved to keychain | Saved to the keychain. Never shown again. |
| 15–22 | Read-only select + rejected UPDATE in select_query | Every read runs read-only. |
| 22–28 | "Changes rows" approval → Reject | Writes wait for your approval. |
| 28–37 | "Destructive" DROP TABLE → Reject | Destructive ones are flagged. |
| 37–44 | Agent setting + "Allow destructive queries?" → Cancel | Skipping approval is opt-in. |
| 44–51 | Stop button → "Cancelled." | Stop any turn, any time. |
| 51–57 | Rate-limit and invalid-key alerts | Errors in plain words. |
| 57–60 | /clear | Start fresh with /clear. |
| 60–63 | Outro | — |

Music: 116 BPM, "warm" progression transposed −2, breakdown 37–44.5s while settings are open, drop at 60s.
