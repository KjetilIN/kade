# Short · Autocomplete + inline errors (17s)

**Output:** `videos/short/s-editor-autocomplete-errors.mp4` · poster `posters/s-editor-autocomplete-errors.jpg` · preview `previews/s-editor-autocomplete-errors.gif`

## /brag prompt

```text
Make a 17-second, 16:9 feature clip of kade's SQL editor. No hook: open inside the app with the composer in SQL mode and push in on it. Type SELECT id, sku, name FROM pr — the autocomplete list (above the editor) shows product_reviews and products; arrow down and accept products. Type ORDER sk and accept "sku": a wavy underline marks it, and hovering shows the parser's message "expected By, found Identifier". Fix it to ORDER BY sku and press Enter; the composer collapses to its pill and the results show 5000 rows · 5ms. Captions: "Autocomplete from your schema." / "Mistakes flagged as you type." / "Press Enter. Done." Light 118 BPM loop, key clicks, ticks on accepted suggestions, a 2.5s outro. Rebuild from composer/sql_editor.rs, sql/autocomplete.rs and sql/parser.rs; use real sample-DB rows.
```

## Real data used

| On screen | Query |
|---|---|
| 5000 rows · 5ms, first rows AUT-000026 … | `SELECT id, sku, name FROM products ORDER BY sku` (timing via psql `\timing`) |

## Beat sheet

| Time | Beat | Caption |
|---|---|---|
| 0–2.7 | Table autocomplete, accept `products` | Autocomplete from your schema. |
| 3–6.8 | `ORDER sku` marker + tooltip, fix to `ORDER BY sku` | Mistakes flagged as you type. |
| 7.1–14.5 | Run, pill, results | Press Enter. Done. |
| 14.5–17 | Outro | — |

Music: 118 BPM, 'warm' −2, light groove.
