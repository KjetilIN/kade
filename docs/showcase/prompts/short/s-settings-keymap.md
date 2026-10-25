# Short · Keymap (17s)

**Output:** `videos/short/s-settings-keymap.mp4` · poster `posters/s-settings-keymap.jpg` · preview `previews/s-settings-keymap.gif`

## /brag prompt

```text
Make a 17-second, 16:9 feature clip of kade's rebindable shortcuts. Press ⌘, (show keycaps): the "Kade Settings" window opens on Keymap / Hotkeys with the defaults — New project ⌘N, Open project ⌘O, Settings ⌘,, Refresh schema ⌘R, Switch model ⌘M, Approve agent statement ⌘Y, Reject agent statement ⌘N. Click Switch model ("Press a shortcut…"), press ⌘⇧M. Rebind Refresh schema to ⌘O: the red box reads "Open project and Refresh schema both use ⌘O. Resolve each duplicate before saving." and Save is disabled with "Resolve shortcut conflicts before saving." Rebind it to ⌘⇧R, Save, then press ⌘⇧R and the schema browser shows "Refreshing…". Captions: "Every shortcut, rebindable." / "Conflicts caught before you save." / "Your keys, your way." Light 120 BPM loop, 2.5s outro. Rebuild from dialog/settings/* and state/keymap.rs; keep the Providers group collapsed and never show Connections/Advanced content.
```

## Real data used

Background grid: the refunded-payments query from `s-results-grid`. Shortcut labels, defaults, display format (⌘⇧M), conflict and footer text come from `state/keymap.rs` and `dialog/settings/{keymap,mod}.rs`.

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–2.5 | ⌘, opens Settings → Keymap | Every shortcut, rebindable. |
| 2.5–3.3 | Switch model → ⌘⇧M | Every shortcut, rebindable. |
| 4.3–8.5 | Refresh schema → ⌘O conflict → ⌘⇧R | Conflicts caught before you save. |
| 10.2–14.5 | Save, ⌘⇧R → Refreshing… | Your keys, your way. |
| 14.5–17 | Outro | — |

Music: 120 BPM, 'warm' +4, light groove.
