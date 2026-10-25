# Short · Themes and accents (18s)

**Output:** `videos/short/s-app-themes-accents.mp4` · poster `posters/s-app-themes-accents.jpg` · preview `previews/s-app-themes-accents.gif`

## /brag prompt

```text
Make an 18-second, 16:9 feature clip for kade's appearance settings. Music and SFX only, a 122 BPM groove. Rebuild Settings → Appearance from components/dialog/settings/appearance.rs ("Color theme": Dark / Light, "Accent color": Amber / Steel / Green / Rust) and use the exact palettes from src/theme/mod.rs and state/settings/appearance.rs. Settings edits a draft and Save applies it and closes the window, so every change lands on Save.

1. 0:00–0:05 · The workspace shows an agent answer in the dark Amber theme. ⌘, opens Settings → Appearance. Click Light, click Steel, Save → the whole app flips to the light theme with the steel accent. Caption: "Dark or light."
2. 0:05–0:15 · Reopen: Green → Save. Reopen: Dark + Rust → Save. Reopen: Amber → Save, back where we started. Caption: "Pick your accent."
3. 0:15.5–0:18 · Outro with github.com/KjetilIN/kade.
```

## Real data used

| On screen | Source |
|---|---|
| Agent answer (Essential Biography, 106 units, reviews 4/2/1/1, avg 4.13) | same read-only queries as L1 |
| Accent hexes — dark: #E8A33D #5B8AA6 #7FA876 #C9634A; light: #A85D00 #43677B #4D7045 #92351F | `AccentColor::hex` in `src/state/settings/appearance.rs` |
| Light palette | `src/theme/mod.rs` light theme |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–5 | Light + Steel → Save | Dark or light. |
| 5–15.3 | Green; Dark + Rust; Amber | Pick your accent. |
| 15.5–18 | Outro | — |

Music: 122 BPM, "lift" progression transposed −3, drop at 15.5s.
