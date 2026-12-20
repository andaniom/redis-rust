# Design System: Emission Rail (`redis-rust`)

- **World:** `operate-c-emission-line-rail` (Emission Rail)
- **Mode:** `operate`
- **Build Path:** `code-led` (referenced against Google Stitch screen `projects/4965134909723062669/screens/1ef846fb8e3745f5b70ecda57799ddf2`)

## Color Tokens

### Charcoal Continuum
- `--bg-void`: `#121417` (main canvas)
- `--bg-rail`: `#16181d` (connection rail & key explorer)
- `--bg-elevated`: `#1a1d22` (active tab & elevated inspector)
- `--bg-input`: `#0e1013` (dark input & code wells — never white)
- `--bg-header`: `#14161a` (top safety band & diagnostics header)
- `--bg-tabbar`: `#101215` (multi-tab strip)
- `--border-graphite`: `#262a33` (1px structural rules)
- `--ink-primary`: `#eae6df` (bone-ivory primary text)
- `--ink-secondary`: `#9ca3af` (secondary text, ≥4.5:1)
- `--ink-muted`: `#8a8e96` (metadata & placeholders)

### Seven Spectral Emission Hairlines
| Wavelength | Hex | Role |
|---|---|---|
| `405nm` | `#A78BFA` | `STM` (Stream) |
| `436nm` | `#818CF8` | `VEC` / `ARR` |
| `486nm` | `#38BDF8` | `STR` / `LST` / `SCAN` |
| `546nm` | `#34D399` | `SET` / `TS` / Local live state |
| `589nm` | `#FACC15` | `HSH` (Hash) & **doubled `3px double #FACC15`** Prod Read-Only lock |
| `615nm` | `#FB923C` | `ZST` (Sorted Set) / Staging |
| `656nm` | `#F87171` | `JSN` (ReJSON) / Critical / Delete |

## Typography
- **UI Labels:** `IBM Plex Sans`
- **Rank Headings:** `Space Grotesk`
- **Data / Keys / TTL / CLI:** `JetBrains Mono` with `font-variant-numeric: tabular-nums`

## Signature Move
Every connection registers against a 1px calibrated vertical axis with state-encoded horizontal tick marks (`solid` connected, `dashed` scanning/connecting, `half` disconnected, `double #FACC15` active Prod Read-Only), and every key row carries a 2px spectral emission hairline matching its Redis data type.
