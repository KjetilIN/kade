# Short · Unlock and connect (17s)

**Output:** `videos/short/s-app-unlock-connect.mp4` · poster `posters/s-app-unlock-connect.jpg` · preview `previews/s-app-unlock-connect.gif`

## /brag prompt

```text
Make a 17-second, 16:9 feature clip for kade: from launch to a connected database. Music and SFX only, a 120 BPM groove. Match the real app's warm dark theme, amber accent and fonts. Rebuild the screens from components/unlock.rs, components/home/*, components/dialog/create_new_project/* with their exact copy. Mask the password; never show a real one.

1. 0:00–0:03 · "Unlock kade" with the keychain line; click "Unlock with Touch ID or password" → "Waiting for you…" → unlocked. Caption: "Unlock with Touch ID."
2. 0:03–0:09 · Home: hexagon, "kade", "A Rust-powered SQL client that adapts to you, with an AI assistant built in.", New project ⌘N / Open project ⌘O, v0.1.0. Click New project → "New connection": type Name, Host, Port, Database, Username, a masked Password. Test connection → "Testing..." → "Connected in 14ms". Connect turns on; click it. Caption: "Connect in seconds."
3. 0:09–0:14 · The workspace opens; the schema sidebar fills in table by table with row counts. Caption: "Your schema, ready."
4. 0:14.5–0:17 · Outro with github.com/KjetilIN/kade.
```

## Real data used

| On screen | Source |
|---|---|
| Host `localhost`, port `5432`, database `kade`, user `kade` | `docker/docker-compose.yml` defaults for the sample DB |
| Sidebar row counts (`~60.0k` orders, `~150.0k` order_items …) | approximate counts from the sample DB |
| `v0.1.0` | `Cargo.toml` version |

"Connected in 14ms" is illustrative: the dialog shows whatever the real test measured.

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–3 | Touch ID unlock | Unlock with Touch ID. |
| 3–9.4 | Home → New connection → Test → Connect | Connect in seconds. |
| 9.4–14.5 | Workspace, schema loads | Your schema, ready. |
| 14.5–17 | Outro | — |

Music: 120 BPM, "lift" progression transposed +2, hit on Connect (9.4s), drop at 14.5s.
