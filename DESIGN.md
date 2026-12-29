# BlockAds Desktop: Design System Specification

The desktop UI is a Windows mineral-slate DNS network console adapted from the functionality of `blockads-android`, keeping only controls backed by the real Rust DNS engine in `src-tauri/`.

## Design Read and Dials

> Reading this as: Windows desktop DNS ad-blocker and telemetry console for privacy-focused users, in a mineral-slate network-instrument style, dial **ENERGY 2 / RHYTHM 3 / MOTION 1**.

- **ENERGY 2 (Balanced)**: Tactile mineral-charcoal dark and crisp warm-paper light surfaces with hairline top sheen, tabular numerals, and a single selectable accent reserved for protection state, active tabs, switches, focus rings, and key actions.
- **RHYTHM 3 (Varied)**: Each screen uses the composition its task requires instead of repeating uniform card grids: Home pairs an asymmetric instrument dial + live DNS pipeline strip with a hairline live query stream; Logs is a dense desktop `<table>` console (collapsing to hairline rows below `768px`); Filters and Rules use single-layer hairline `divide-y` lists with zero nested bordered cards; Diagnostics pairs a circular SVG arc meter with an interactive Y-axis time-series chart and ledger rows; Settings is a 2-column desktop control console.
- **MOTION 1 (Restrained)**: Hover, active, focus, and dial-state transitions only. No endless idle pulse loops. All non-essential transitions stop under `prefers-reduced-motion: reduce`.

## Identity Motif & Purpose Reasons (R-31)

- **36-tick radial protection dial (`PowerButton.tsx`)**: Encodes real `blockRate` directly around the single primary power trigger, giving BlockAds Desktop a recognizable hardware-instrument focal point.
- **Segmented `RatioBar` (`ActivityChart.tsx`)**: Shared 6-7px horizontal split bar showing real blocked vs allowed proportion across Home and Diagnostics.
- **Single-layer hairline ledgers (`.panel` + `divide-y`)**: Avoids nested bordered boxes while separating dense DNS records, subscriptions, rules, and diagnostic specs cleanly.
- **Typography (`Segoe UI Variable Text` + `Cascadia Mono` / `Consolas`)**: Native Windows UI sans keeps body text crisp with zero remote font blocking; tabular monospace (`.mono-data`) applies strictly to DNS wire tokens (hostnames, IPs, ports, timestamps, record types, targets, URLs) so numeric columns align vertically.
- **Radius hierarchy (R-11)**: Panels `14px`, desktop buttons/inputs/segmented controls `8px`, technical status tags `5px`, `999px` reserved strictly for the circular Power Dial and functional `ToggleSwitch`.
- **Elevation & glow discipline (R-10, R-12, R-13)**: Zero glassmorphism blur. Panels stay matte with a `1px` border and subtle dark-mode inset sheen (`inset 0 1px 0 rgba(255,255,255,0.04)`). Only the Splash modal carries `--elev-modal`, and only the centered Power Dial carries a subtle radial tint.
- **Collapsible navigation shell (`Sidebar.tsx`)**: Groups destinations into `Monitor` (`Home`, `Logs`, `Stats`) and `Control` (`Filters`, `Rules`, `Settings`), supports `224px <-> 68px` collapse with `aria-expanded`, shows real engine listener and DoH circuit status in the footer, and reflows into a bottom bar below `768px`.

## Palette and Verified WCAG AA Contrast

Every pairing in `frontend/src/style.css` was measured with `contrast-check.py` (minimum 4.5:1 normal text, 3.0:1 non-text UI):

| Mode | Token | Hex | Measured Contrast |
| :--- | :--- | :--- | :--- |
| Dark | `--color-bg` / `--color-surface` / `--color-surface-elevated` | `#0c0f12` / `#13171c` / `#1a2027` | Base layers |
| Dark | `--color-on-surface` | `#eef2f6` | 17.08:1 on `#0c0f12`, 16.00:1 on `#13171c` |
| Dark | `--color-on-surface-variant` | `#9aa6b2` | 7.75:1 on `#0c0f12`, 7.26:1 on `#13171c`, 6.62:1 on `#1a2027` |
| Dark | `--color-outline` | `#7a8694` | 4.85:1 on `#13171c`, 4.43:1 on `#1a2027` (non-text 3.0:1 PASS) |
| Light | `--color-bg` / `--color-surface` / `--color-surface-elevated` | `#f3f5f7` / `#ffffff` / `#edf0f3` | Base layers |
| Light | `--color-on-surface` | `#11161c` | 16.63:1 on `#f3f5f7`, 18.18:1 on `#ffffff` |
| Light | `--color-on-surface-variant` | `#4a5562` | 6.94:1 on `#f3f5f7`, 7.59:1 on `#ffffff`, 6.64:1 on `#edf0f3` |
| Light | `--color-outline` | `#646e78` | 4.54:1 on `#edf0f3` (non-text 3.0:1 PASS) |

### Accent Presets (`data-theme` + `data-accent`)

- **Green** (default): Dark `#2fd367` (`9.11:1` on surface, `#052a12` ink `7.90:1`, `#8ef0ae`/`#102e1b` `10.66:1`); Light `#147a38` (`5.43:1` on surface, `#dcf5e4` container `4.71:1`).
- **Blue**: Dark `#60a5fa` (`7.08:1` on surface, `#0b0f14` ink `7.56:1`); Light `#1d4ed8` (`5.49:1` on `#dbeafe`).
- **Teal**: Dark `#2dd4bf` (`9.67:1` on surface, `#0b0f14` ink `10.32:1`); Light `#0f766e` (`4.86:1` on `#ccfbf1`).
- **Amber**: Dark `#fbbf24` (`10.78:1` on surface, `#0b0f14` ink `11.51:1`); Light `#b45309` (`5.02:1` on surface, `#92400e`/`#fef3c7` `6.37:1`).
- **Rose**: Dark `#fb7185` (`6.69:1` on surface, `#0b0f14` ink `7.14:1`); Light `#be123c` (`6.29:1` on surface, `#9f1239`/`#ffe4e6` `6.68:1`).
- **Semantic danger**: Dark `#ff6b6b` (`6.48:1` on surface, `#fca5a5`/`#35161a` `8.64:1`); Light `#b91c1c` (`6.47:1` on surface, `#991b1b`/`#fee2e2` `6.80:1`). Danger button `#ffffff`/`#dc2626` = `4.83:1`.
